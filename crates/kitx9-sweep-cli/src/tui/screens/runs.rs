//! The Runs screen: past runs newest first, per-item detail pane, undo and purge.
//!
//! * All engine calls go through [`crate::tui::backend::TuiBackend`].
//! * Loading runs, undoing a run and purging expired trash run on background
//!   threads via [`Ctx::spawn`].
//! * Undone runs cannot be undone again.
//! * Purge requires typing `purge` and pressing Enter; it never purges without
//!   explicit confirmation.

use std::cell::Cell;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format, format_plural, text};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{ApprovedBy, Lang, RunEntry, RunId, RunOutcome, RunStatus, TicketState};
use kitx9_sweep_engine::usecases::purge::{PurgeReport, PurgeRequest};
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary};
use kitx9_sweep_engine::usecases::undo::UndoReport;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::tui::app::{Action, App, AppEvent, Ctx, ScreenView};
use crate::tui::backend::{BackendError, BackendResult};
use crate::tui::theme::Theme;
use crate::tui::widgets::{self, Hint};

// List column widths. The time column holds the local time with its offset;
// the Undone column is dropped below `UNDONE_MIN_WIDTH` (the dimmed row
// still marks undone runs).
const TIME_W: usize = 23;
const PLAN_W: usize = display::SHORT_HASH_LEN;
const BY_W: usize = 6;
const ITEMS_W: usize = 5;
const FREED_W: usize = 9;
const PENDING_W: usize = 9;
const UNDONE_W: usize = 6;
const UNDONE_MIN_WIDTH: usize = 96;

// Detail entry column widths.
const OUTCOME_W: usize = 22;
const DETAIL_SIZE_W: usize = 10;

/// Exact confirmation word required before purging trashed items.
const PURGE_CONFIRM_WORD: &str = "purge";

#[derive(Debug, Default)]
enum Load {
    #[default]
    Idle,
    Loading,
    Ready,
    Failed(String),
}

#[derive(Debug)]
enum Busy {
    Undoing(RunId),
    Purging,
}

#[derive(Debug)]
enum Modal {
    UndoConfirm(RunId),
    UndoResult(UndoReport),
    PurgeConfirm { input: String, mismatch: bool },
}

#[derive(Debug, Default)]
pub struct RunsScreen {
    load: Load,
    runs: Vec<RunSummary>,
    cursor: usize,
    offset: Cell<usize>,
    detail: Option<(RunId, Result<RunDetail, String>)>,
    detail_focus: bool,
    detail_cursor: usize,
    detail_offset: Cell<usize>,
    modal: Option<Modal>,
    busy: Option<Busy>,
    /// The purge the confirm dialog offers, built from the user's config
    /// when the dialog opens.
    purge: PurgeRequest,
}

impl RunsScreen {
    fn start_load(&mut self, ctx: &mut Ctx) {
        if matches!(self.load, Load::Loading) {
            return;
        }
        self.load = Load::Loading;
        ctx.spawn(|backend| AppEvent::RunsLoaded(backend.runs()));
    }

    fn finish_load(&mut self, result: &BackendResult<Vec<RunSummary>>, ctx: &mut Ctx) {
        match result {
            Ok(runs) => {
                let prev_id = self.runs.get(self.cursor).map(|r| r.id.clone());
                self.runs = runs.clone();
                self.cursor = prev_id
                    .and_then(|id| self.runs.iter().position(|r| r.id == id))
                    .unwrap_or(0)
                    .min(self.runs.len().saturating_sub(1));
                self.offset.set(0);
                self.detail = None;
                self.load = Load::Ready;
                self.refresh_detail(ctx);
            }
            Err(BackendError(detail)) => {
                self.load = Load::Failed(detail.clone());
            }
        }
    }

    fn finish_undo(&mut self, result: &BackendResult<UndoReport>, ctx: &mut Ctx) {
        self.busy = None;
        match result {
            Ok(report) => {
                self.modal = Some(Modal::UndoResult(report.clone()));
                self.start_load(ctx);
            }
            Err(BackendError(detail)) => {
                ctx.error(format(
                    ctx.lang,
                    "tui.runs.undo_failed",
                    &[("detail", detail)],
                ));
            }
        }
    }

    fn finish_purge(&mut self, result: &BackendResult<PurgeReport>, ctx: &mut Ctx) {
        self.busy = None;
        match result {
            Ok(report) => {
                if report.purged_items == 0 {
                    ctx.info(format(
                        ctx.lang,
                        "tui.runs.purge_nothing",
                        &[
                            ("hours", &self.purge.retention_hours.to_string()),
                            ("skipped", &report.skipped_young.to_string()),
                        ],
                    ));
                } else {
                    ctx.info(format_plural(
                        ctx.lang,
                        "tui.runs.purge_done",
                        report.purged_items,
                        &[
                            ("items", &report.purged_items.to_string()),
                            ("bytes", &display::size(report.freed_bytes)),
                            ("skipped", &report.skipped_young.to_string()),
                        ],
                    ));
                }
                self.start_load(ctx);
            }
            Err(BackendError(detail)) => {
                ctx.error(format(
                    ctx.lang,
                    "tui.runs.purge_failed",
                    &[("detail", detail)],
                ));
            }
        }
    }

    fn refresh_detail(&mut self, ctx: &mut Ctx) {
        let Some(run) = self.runs.get(self.cursor) else {
            self.detail = None;
            self.detail_focus = false;
            return;
        };
        if self
            .detail
            .as_ref()
            .is_some_and(|(cached_id, _)| cached_id == &run.id)
        {
            return;
        }
        let id = run.id.clone();
        let res = ctx.backend.run_detail(&id).map_err(|e| e.0);
        self.detail = Some((id, res));
        self.detail_cursor = 0;
        self.detail_offset.set(0);
    }

    fn detail_entries_len(&self) -> usize {
        match &self.detail {
            Some((_, Ok(d))) => d.entries.len(),
            _ => 0,
        }
    }

    fn move_cursor(&mut self, delta: isize, ctx: &mut Ctx) {
        let len = self.runs.len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        self.cursor = self.cursor.saturating_add_signed(delta).min(len - 1);
        self.refresh_detail(ctx);
    }

    fn move_detail_cursor(&mut self, delta: isize) {
        let len = self.detail_entries_len();
        if len == 0 {
            self.detail_cursor = 0;
            return;
        }
        self.detail_cursor = self.detail_cursor.saturating_add_signed(delta).min(len - 1);
    }

    fn open_undo(&mut self, ctx: &mut Ctx) {
        let Some(run) = self.runs.get(self.cursor) else {
            return;
        };
        if run.undone {
            ctx.error(text(ctx.lang, "tui.runs.already_undone"));
            return;
        }
        self.modal = Some(Modal::UndoConfirm(run.id.clone()));
    }

    fn open_purge(&mut self, ctx: &mut Ctx) {
        // The TUI only runs with a terminal on stdin and stdout, so a
        // configured short retention is allowed here, as at the CLI.
        self.purge = PurgeRequest::from_config(&ctx.backend.config(), false, true);
        self.modal = Some(Modal::PurgeConfirm {
            input: String::new(),
            mismatch: false,
        });
    }

    fn handle_modal_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action {
        let Some(modal) = self.modal.take() else {
            return Action::None;
        };
        match modal {
            Modal::UndoConfirm(run_id) => match key.code {
                KeyCode::Char('y' | 'Y') => {
                    let id = run_id.clone();
                    self.busy = Some(Busy::Undoing(run_id));
                    ctx.spawn(move |backend| AppEvent::UndoDone(backend.undo(&id)));
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {}
                _ => {
                    self.modal = Some(Modal::UndoConfirm(run_id));
                }
            },
            Modal::UndoResult(report) => {
                if !matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                    self.modal = Some(Modal::UndoResult(report));
                }
            }
            Modal::PurgeConfirm {
                mut input,
                mut mismatch,
            } => match key.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    if input == PURGE_CONFIRM_WORD {
                        self.busy = Some(Busy::Purging);
                        let request = self.purge.clone();
                        ctx.spawn(move |backend| AppEvent::PurgeDone(backend.purge(&request)));
                    } else {
                        mismatch = true;
                        self.modal = Some(Modal::PurgeConfirm { input, mismatch });
                    }
                }
                KeyCode::Backspace => {
                    input.pop();
                    mismatch = false;
                    self.modal = Some(Modal::PurgeConfirm { input, mismatch });
                }
                KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                    input.push(c);
                    mismatch = false;
                    self.modal = Some(Modal::PurgeConfirm { input, mismatch });
                }
                _ => {
                    self.modal = Some(Modal::PurgeConfirm { input, mismatch });
                }
            },
        }
        Action::None
    }

    // ----- rendering -----

    fn render_list(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        let [header, rows_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(1)]).areas(area);

        let show_undone = area.width as usize >= UNDONE_MIN_WIDTH;
        let fixed = TIME_W
            + PLAN_W
            + BY_W
            + ITEMS_W
            + FREED_W
            + PENDING_W
            + if show_undone { UNDONE_W + 7 } else { 6 };
        let id_w = (area.width as usize).saturating_sub(fixed).max(6);

        let mut header_text = format!(
            "{} {} {} {} {} {} {}",
            widgets::fit(&text(lang, "tui.runs.col.id"), id_w),
            widgets::fit(&text(lang, "tui.runs.col.time"), TIME_W),
            widgets::fit(&text(lang, "tui.runs.col.plan"), PLAN_W),
            widgets::fit(&text(lang, "tui.runs.col.by"), BY_W),
            widgets::fit_right(&text(lang, "tui.runs.col.items"), ITEMS_W),
            widgets::fit_right(&text(lang, "tui.runs.col.freed"), FREED_W),
            widgets::fit_right(&text(lang, "tui.runs.col.pending"), PENDING_W),
        );
        if show_undone {
            header_text.push(' ');
            header_text.push_str(&widgets::fit(&text(lang, "tui.runs.col.undone"), UNDONE_W));
        }
        frame.render_widget(
            Paragraph::new(Line::styled(
                header_text,
                theme.dim().add_modifier(Modifier::UNDERLINED),
            )),
            header,
        );

        let height = rows_area.height as usize;
        if height == 0 {
            return;
        }
        let mut offset = self.offset.get();
        if self.cursor < offset {
            offset = self.cursor;
        } else if self.cursor >= offset + height {
            offset = self.cursor + 1 - height;
        }
        self.offset.set(offset);

        let lines: Vec<Line> = self
            .runs
            .iter()
            .enumerate()
            .skip(offset)
            .take(height)
            .map(|(pos, run)| {
                let offset = app.backend.tz_offset_secs(run.started_at);
                let mut line = run_row(theme, lang, run, id_w, offset, show_undone);
                if pos == self.cursor {
                    line = line.patch_style(theme.cursor());
                }
                line
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), rows_area);
    }

    fn render_detail(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        let Some(run) = self.runs.get(self.cursor) else {
            return;
        };
        let title = format(lang, "tui.runs.detail_title", &[("id", &run.id.0)]);
        let border_style = if self.detail_focus {
            theme.accent()
        } else {
            theme.dim()
        };
        let block = Block::bordered()
            .title(Line::styled(format!(" {title} "), theme.bold()))
            .border_style(border_style);
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if inner.height == 0 || inner.width == 0 {
            return;
        }

        let [meta_area, entries_area] =
            Layout::vertical([Constraint::Length(2), Constraint::Min(0)]).areas(inner);

        let meta_line = Line::styled(
            format(
                lang,
                "tui.runs.detail_meta",
                &[
                    (
                        "time",
                        &display::local_time(
                            run.started_at,
                            app.backend.tz_offset_secs(run.started_at),
                        ),
                    ),
                    ("plan", &run.plan_hash.short()),
                    ("by", &approved_by_full(run.approved_by.as_ref(), lang)),
                    ("status", &status_label(lang, run.status)),
                ],
            ),
            theme.normal(),
        );
        let totals_line = Line::styled(
            format(
                lang,
                "tui.runs.detail_totals",
                &[
                    ("items", &run.items.to_string()),
                    ("freed", &display::size(run.freed)),
                    ("pending", &display::size(run.pending_trash)),
                ],
            ),
            theme.dim(),
        );
        frame.render_widget(Paragraph::new(vec![meta_line, totals_line]), meta_area);

        if entries_area.height == 0 {
            return;
        }

        match &self.detail {
            Some((_, Ok(detail))) if detail.entries.is_empty() => {
                frame.render_widget(
                    Paragraph::new(Line::styled(
                        text(lang, "tui.runs.detail_empty"),
                        theme.dim(),
                    )),
                    entries_area,
                );
            }
            Some((_, Ok(detail))) => {
                self.render_entries(frame, entries_area, app, &detail.entries);
            }
            Some((_, Err(err))) => {
                frame.render_widget(
                    Paragraph::new(Line::styled(
                        format(lang, "tui.runs.detail_failed", &[("detail", err)]),
                        theme.danger(),
                    ))
                    .wrap(Wrap { trim: true }),
                    entries_area,
                );
            }
            None => {}
        }
    }

    fn render_entries(&self, frame: &mut Frame, area: Rect, app: &App, entries: &[RunEntry]) {
        let (theme, lang) = (&app.theme, app.lang);
        let [col_header, list_area] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);

        let path_w = (area.width as usize)
            .saturating_sub(OUTCOME_W + DETAIL_SIZE_W + 2)
            .max(8);

        let header = format!(
            "{} {} {}",
            widgets::fit(&text(lang, "tui.runs.col.path"), path_w),
            widgets::fit(&text(lang, "tui.runs.col.outcome"), OUTCOME_W),
            widgets::fit_right(&text(lang, "tui.runs.col.size"), DETAIL_SIZE_W),
        );
        frame.render_widget(
            Paragraph::new(Line::styled(
                header,
                theme.dim().add_modifier(Modifier::UNDERLINED),
            )),
            col_header,
        );

        let height = list_area.height as usize;
        if height == 0 {
            return;
        }
        let mut offset = self.detail_offset.get();
        if self.detail_cursor < offset {
            offset = self.detail_cursor;
        } else if self.detail_cursor >= offset + height {
            offset = self.detail_cursor + 1 - height;
        }
        self.detail_offset.set(offset);

        let lines: Vec<Line> = entries
            .iter()
            .enumerate()
            .skip(offset)
            .take(height)
            .map(|(pos, entry)| {
                let mut line = entry_row(theme, lang, app.home.as_deref(), entry, path_w);
                if self.detail_focus && pos == self.detail_cursor {
                    line = line.patch_style(theme.cursor());
                }
                line
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), list_area);
    }

    fn render_busy(&self, frame: &mut Frame, area: Rect, app: &App, busy: &Busy) {
        let (theme, lang) = (&app.theme, app.lang);
        let label = match busy {
            Busy::Undoing(id) => format(lang, "tui.runs.undoing", &[("id", &id.0)]),
            Busy::Purging => text(lang, "tui.runs.purging"),
        };
        let msg = format!("{} {label}", widgets::spinner(app.tick));
        let rect = widgets::centered(area, area.width.min(60), 3);
        let inner = widgets::popup(frame, rect, theme, &text(lang, "tui.tab.runs"));
        frame.render_widget(
            Paragraph::new(Line::styled(msg, theme.accent())).centered(),
            inner,
        );
    }

    fn render_modal(&self, frame: &mut Frame, area: Rect, app: &App, modal: &Modal) {
        let (theme, lang) = (&app.theme, app.lang);
        match modal {
            Modal::UndoConfirm(run_id) => {
                let lines = vec![
                    Line::styled(
                        format(lang, "tui.runs.undo_confirm", &[("id", &run_id.0)]),
                        theme.bold(),
                    ),
                    Line::styled(text(lang, "tui.runs.undo_confirm_note"), theme.dim()),
                    Line::default(),
                    Line::styled(text(lang, "tui.runs.undo_confirm_prompt"), theme.accent()),
                ];
                let rect = widgets::centered(area, area.width.min(64), 6);
                let inner = widgets::popup(frame, rect, theme, &text(lang, "tui.runs.undo_title"));
                frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
            }
            Modal::UndoResult(report) => {
                let lines = vec![
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.undo_result_run",
                            &[
                                ("id", &report.run_id.0),
                                ("status", &status_label(lang, report.status)),
                            ],
                        ),
                        theme.bold(),
                    ),
                    Line::default(),
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.undo_result_restored",
                            &[("count", &report.restored_count.to_string())],
                        ),
                        theme.ok(),
                    ),
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.undo_result_gone",
                            &[("count", &report.gone_count.to_string())],
                        ),
                        if report.gone_count > 0 {
                            theme.warn()
                        } else {
                            theme.normal()
                        },
                    ),
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.undo_result_not_undoable",
                            &[("count", &report.not_undoable_count.to_string())],
                        ),
                        theme.dim(),
                    ),
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.undo_result_failed",
                            &[("count", &report.failed_count.to_string())],
                        ),
                        if report.failed_count > 0 {
                            theme.danger()
                        } else {
                            theme.normal()
                        },
                    ),
                    Line::default(),
                    Line::styled(text(lang, "tui.runs.undo_result_close"), theme.dim()),
                ];
                let rect = widgets::centered(area, area.width.min(56), 10);
                let inner = widgets::popup(
                    frame,
                    rect,
                    theme,
                    &text(lang, "tui.runs.undo_result_title"),
                );
                frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
            }
            Modal::PurgeConfirm { input, mismatch } => {
                let mut lines = vec![
                    Line::styled(
                        format(
                            lang,
                            "tui.runs.purge_rule",
                            &[("hours", &self.purge.retention_hours.to_string())],
                        ),
                        theme.normal(),
                    ),
                    Line::styled(text(lang, "tui.runs.purge_scope"), theme.warn()),
                    Line::default(),
                    Line::styled(text(lang, "tui.runs.purge_prompt"), theme.bold()),
                    Line::from(vec![
                        Span::styled("> ", theme.accent()),
                        Span::styled(input.clone(), theme.accent()),
                        Span::styled("_", theme.accent()),
                    ]),
                ];
                if *mismatch {
                    lines.push(Line::styled(
                        text(lang, "tui.runs.purge_mismatch"),
                        theme.danger(),
                    ));
                }
                let height = if *mismatch { 11 } else { 10 };
                let rect = widgets::centered(area, area.width.min(72), height);
                let inner = widgets::popup(frame, rect, theme, &text(lang, "tui.runs.purge_title"));
                frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
            }
        }
    }
}

impl ScreenView for RunsScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        match &self.load {
            Load::Idle | Load::Loading => {
                let msg = format!(
                    "{} {}",
                    widgets::spinner(app.tick),
                    text(lang, "tui.runs.loading")
                );
                let r = widgets::centered(area, area.width, 1);
                frame.render_widget(
                    Paragraph::new(Line::styled(msg, theme.accent())).centered(),
                    r,
                );
            }
            Load::Failed(detail) => {
                let msg = format(lang, "tui.runs.failed", &[("detail", detail)]);
                let r = widgets::centered(area, area.width, 3);
                frame.render_widget(
                    Paragraph::new(Line::styled(msg, theme.danger()))
                        .centered()
                        .wrap(Wrap { trim: true }),
                    r,
                );
            }
            Load::Ready if self.runs.is_empty() => {
                let r = widgets::centered(area, area.width, 1);
                frame.render_widget(
                    Paragraph::new(Line::styled(text(lang, "tui.runs.empty"), theme.dim()))
                        .centered(),
                    r,
                );
            }
            Load::Ready => {
                let [list_area, detail_area] =
                    Layout::vertical([Constraint::Percentage(45), Constraint::Percentage(55)])
                        .areas(area);
                self.render_list(frame, list_area, app);
                self.render_detail(frame, detail_area, app);
            }
        }

        if let Some(busy) = &self.busy {
            self.render_busy(frame, area, app, busy);
        } else if let Some(modal) = &self.modal {
            self.render_modal(frame, area, app, modal);
        }
    }

    fn handle_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action {
        if self.busy.is_some() {
            return Action::None;
        }
        if self.modal.is_some() {
            return self.handle_modal_key(key, ctx);
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Unhandled;
        }
        if self.detail_focus {
            match key.code {
                KeyCode::Down | KeyCode::Char('j') => self.move_detail_cursor(1),
                KeyCode::Up | KeyCode::Char('k') => self.move_detail_cursor(-1),
                KeyCode::PageDown => self.move_detail_cursor(10),
                KeyCode::PageUp => self.move_detail_cursor(-10),
                KeyCode::Home | KeyCode::Char('g') => self.detail_cursor = 0,
                KeyCode::End | KeyCode::Char('G') => {
                    self.detail_cursor = self.detail_entries_len().saturating_sub(1);
                }
                KeyCode::Esc | KeyCode::Enter => self.detail_focus = false,
                KeyCode::Char('u') => self.open_undo(ctx),
                KeyCode::Char('P') => self.open_purge(ctx),
                KeyCode::Char('r') => self.start_load(ctx),
                _ => return Action::Unhandled,
            }
            return Action::None;
        }
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1, ctx),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1, ctx),
            KeyCode::PageDown => self.move_cursor(10, ctx),
            KeyCode::PageUp => self.move_cursor(-10, ctx),
            KeyCode::Home | KeyCode::Char('g') => {
                self.cursor = 0;
                self.refresh_detail(ctx);
            }
            KeyCode::End | KeyCode::Char('G') => {
                self.cursor = self.runs.len().saturating_sub(1);
                self.refresh_detail(ctx);
            }
            KeyCode::Enter if !self.runs.is_empty() => {
                self.detail_focus = true;
                self.refresh_detail(ctx);
            }
            KeyCode::Char('u') => self.open_undo(ctx),
            KeyCode::Char('P') => self.open_purge(ctx),
            KeyCode::Char('r') => self.start_load(ctx),
            _ => return Action::Unhandled,
        }
        Action::None
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut Ctx) {
        match event {
            AppEvent::RunsLoaded(result) => self.finish_load(result, ctx),
            AppEvent::UndoDone(result) => self.finish_undo(result, ctx),
            AppEvent::PurgeDone(result) => self.finish_purge(result, ctx),
            _ => {}
        }
    }

    fn on_enter(&mut self, ctx: &mut Ctx) {
        if self.busy.is_none() {
            self.start_load(ctx);
        }
    }

    fn hints(&self) -> Vec<Hint> {
        if let Some(modal) = &self.modal {
            return match modal {
                Modal::UndoConfirm(_) => vec![
                    ("y", "tui.runs.hint_confirm"),
                    ("n/Esc", "tui.runs.hint_cancel"),
                ],
                Modal::UndoResult(_) => vec![("Esc", "tui.hint.close")],
                Modal::PurgeConfirm { .. } => vec![
                    ("Enter", "tui.runs.hint_confirm"),
                    ("Esc", "tui.runs.hint_cancel"),
                ],
            };
        }
        if self.detail_focus {
            return vec![
                ("j/k", "tui.runs.hint_scroll"),
                ("Esc", "tui.runs.hint_back"),
                ("u", "tui.runs.hint_undo"),
                ("P", "tui.runs.hint_purge"),
                ("r", "tui.runs.hint_reload"),
            ];
        }
        vec![
            ("Enter", "tui.runs.hint_detail"),
            ("u", "tui.runs.hint_undo"),
            ("P", "tui.runs.hint_purge"),
            ("r", "tui.runs.hint_reload"),
        ]
    }
}

fn run_row(
    theme: &Theme,
    lang: Lang,
    run: &RunSummary,
    id_w: usize,
    tz_offset: i64,
    show_undone: bool,
) -> Line<'static> {
    let base = if run.undone {
        theme.dim()
    } else {
        theme.normal()
    };
    let undone_text = if run.undone {
        text(lang, "tui.runs.undone_yes")
    } else {
        text(lang, "tui.runs.undone_no")
    };
    let undone_style = if run.undone {
        theme.warn()
    } else {
        theme.dim()
    };
    let mut spans = vec![
        Span::styled(widgets::fit(&run.id.0, id_w), base),
        Span::raw(" "),
        Span::styled(
            widgets::fit(&display::local_time(run.started_at, tz_offset), TIME_W),
            base,
        ),
        Span::raw(" "),
        Span::styled(widgets::fit(&run.plan_hash.short(), PLAN_W), theme.dim()),
        Span::raw(" "),
        Span::styled(
            widgets::fit(&approved_by_short(run.approved_by.as_ref(), lang), BY_W),
            base,
        ),
        Span::raw(" "),
        Span::styled(widgets::fit_right(&run.items.to_string(), ITEMS_W), base),
        Span::raw(" "),
        Span::styled(widgets::fit_right(&display::size(run.freed), FREED_W), base),
        Span::raw(" "),
        Span::styled(
            widgets::fit_right(&display::size(run.pending_trash), PENDING_W),
            base,
        ),
    ];
    if show_undone {
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            widgets::fit(&undone_text, UNDONE_W),
            undone_style,
        ));
    }
    Line::from(spans)
}

fn entry_row(
    theme: &Theme,
    lang: Lang,
    home: Option<&str>,
    entry: &RunEntry,
    path_w: usize,
) -> Line<'static> {
    let shown_path = widgets::shorten_path(&entry.path, home, path_w);
    let (outcome_text, outcome_style, size_text) = match &entry.outcome {
        RunOutcome::Trashed { ticket } => {
            let (label, style) = match &ticket.state {
                TicketState::InTrash => (text(lang, "tui.runs.outcome_trashed"), theme.ok()),
                TicketState::Restored { .. } => {
                    (text(lang, "tui.runs.outcome_restored"), theme.ok())
                }
                TicketState::Purged { .. } => (text(lang, "tui.runs.outcome_purged"), theme.dim()),
                TicketState::Gone { .. } => (text(lang, "tui.runs.outcome_gone"), theme.dim()),
                TicketState::Skipped { reason, .. } => (
                    format(
                        lang,
                        "tui.runs.outcome_left",
                        &[("reason", &text(lang, reason.message_key()))],
                    ),
                    theme.warn(),
                ),
            };
            (label, style, display::size(ticket.bytes_reclaimable))
        }
        RunOutcome::NativeCommandRan { exit_status } => (
            format(
                lang,
                "tui.runs.outcome_native",
                &[("exit_status", &exit_status.to_string())],
            ),
            if *exit_status == 0 {
                theme.ok()
            } else {
                theme.danger()
            },
            "-".to_owned(),
        ),
        RunOutcome::Skipped { reason } => (
            format(
                lang,
                "tui.runs.outcome_skipped",
                &[("reason", &skip_reason_label(lang, reason))],
            ),
            theme.warn(),
            "-".to_owned(),
        ),
        RunOutcome::Failed { code } => (
            format(lang, "tui.runs.outcome_failed", &[("code", code)]),
            theme.danger(),
            "-".to_owned(),
        ),
    };
    Line::from(vec![
        Span::styled(widgets::fit(&shown_path, path_w), theme.normal()),
        Span::raw(" "),
        Span::styled(widgets::fit(&outcome_text, OUTCOME_W), outcome_style),
        Span::raw(" "),
        Span::styled(
            widgets::fit_right(&size_text, DETAIL_SIZE_W),
            theme.normal(),
        ),
    ])
}

fn approved_by_short(by: Option<&ApprovedBy>, lang: Lang) -> String {
    match by {
        Some(ApprovedBy::Tty) => "tty".to_owned(),
        Some(ApprovedBy::Tui) => "tui".to_owned(),
        Some(ApprovedBy::Gui) => "gui".to_owned(),
        Some(ApprovedBy::Policy { .. }) => text(lang, "tui.runs.approved_policy"),
        None => text(lang, "tui.runs.approved_unknown"),
    }
}

fn approved_by_full(by: Option<&ApprovedBy>, lang: Lang) -> String {
    match by {
        Some(v) => String::from(v.clone()),
        None => text(lang, "tui.runs.approved_unknown"),
    }
}

fn status_label(lang: Lang, status: RunStatus) -> String {
    text(lang, status.label_key())
}

fn skip_reason_label(lang: Lang, reason: &SkipReason) -> String {
    text(lang, reason.message_key())
}
