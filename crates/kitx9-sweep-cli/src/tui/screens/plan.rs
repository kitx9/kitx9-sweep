//! The Plan screen: saved plans on the left, details and items of the
//! selected plan on the right.
//!
//! * Plans created by an agent appear here too, because the state directory
//!   is shared.
//! * `Enter` on a pending plan opens the Approve screen for that plan.
//! * `d` hides an expired plan from the view only; it never deletes files.

use std::cell::Cell;
use std::collections::BTreeSet;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{Lang, Plan, PlanAction, PlanHash, PlanItem, Timestamp};
use kitx9_sweep_engine::usecases::plan::{PlanStatus, PlanSummary};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use crate::tui::app::{Action, App, Ctx, Screen, ScreenView};
use crate::tui::theme::Theme;
use crate::tui::widgets::{self, Hint};

const SHORT_HASH_LIST: usize = 8;
const SHORT_HASH_DETAIL: usize = 12;
const LABEL_W: usize = 9;
const PREFIX_W: usize = 2;
const RISK_W: usize = 12;
const SIZE_W: usize = 11;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Focus {
    #[default]
    Plans,
    Items,
}

#[derive(Debug, Default)]
enum Load {
    #[default]
    Idle,
    Ready,
    Failed(String),
}

#[derive(Debug, Default)]
pub struct PlanScreen {
    load: Load,
    plans: Vec<PlanSummary>,
    /// Expired plans hidden by `d` (view only; never deletes files).
    hidden: BTreeSet<PlanHash>,
    plan_cursor: usize,
    plan_offset: Cell<usize>,
    detail: Option<Result<Plan, String>>,
    focus: Focus,
    item_cursor: usize,
    item_offset: Cell<usize>,
}

impl PlanScreen {
    fn reload(&mut self, ctx: &mut Ctx, prefer_app_hash: bool) {
        let prev_hash = self.selected_summary().map(|s| s.plan_hash.clone());
        match ctx.backend.list_plans() {
            Ok(all) => {
                self.plans = all
                    .into_iter()
                    .filter(|s| !self.hidden.contains(&s.plan_hash))
                    .collect();
                self.load = Load::Ready;

                let target = if prefer_app_hash {
                    ctx.plan_hash.as_ref().or(prev_hash.as_ref())
                } else {
                    prev_hash.as_ref().or(ctx.plan_hash.as_ref())
                };
                self.plan_cursor = target
                    .and_then(|h| self.plans.iter().position(|s| &s.plan_hash == h))
                    .unwrap_or(0);
                self.clamp_plan_cursor();
                if self.plans.is_empty() {
                    self.focus = Focus::Plans;
                }
                self.load_selected(ctx);
            }
            Err(e) => {
                self.load = Load::Failed(e.0);
                self.plans.clear();
                self.detail = None;
                self.plan_cursor = 0;
                self.focus = Focus::Plans;
            }
        }
    }

    fn selected_summary(&self) -> Option<&PlanSummary> {
        self.plans.get(self.plan_cursor)
    }

    fn clamp_plan_cursor(&mut self) {
        self.plan_cursor = self.plan_cursor.min(self.plans.len().saturating_sub(1));
    }

    fn clamp_item_cursor(&mut self) {
        let len = self.item_count();
        self.item_cursor = self.item_cursor.min(len.saturating_sub(1));
    }

    fn item_count(&self) -> usize {
        match &self.detail {
            Some(Ok(plan)) => plan.items.len(),
            _ => 0,
        }
    }

    fn load_selected(&mut self, ctx: &mut Ctx) {
        let Some(summary) = self.selected_summary() else {
            self.detail = None;
            self.item_cursor = 0;
            self.item_offset.set(0);
            return;
        };
        let hash = summary.plan_hash.clone();
        let unchanged = matches!(&self.detail, Some(Ok(p)) if p.plan_hash == hash);
        self.detail = Some(ctx.backend.load_plan(&hash).map_err(|e| e.0));
        if !unchanged {
            self.item_cursor = 0;
            self.item_offset.set(0);
        } else {
            self.clamp_item_cursor();
        }
    }

    fn move_cursor(&mut self, delta: isize, ctx: &mut Ctx) {
        match self.focus {
            Focus::Plans => {
                let len = self.plans.len();
                if len == 0 {
                    return;
                }
                let next = self.plan_cursor.saturating_add_signed(delta).min(len - 1);
                if next != self.plan_cursor {
                    self.plan_cursor = next;
                    self.load_selected(ctx);
                }
            }
            Focus::Items => {
                let len = self.item_count();
                if len == 0 {
                    return;
                }
                self.item_cursor = self.item_cursor.saturating_add_signed(delta).min(len - 1);
            }
        }
    }

    fn jump_cursor(&mut self, to_end: bool, ctx: &mut Ctx) {
        match self.focus {
            Focus::Plans => {
                let next = if to_end {
                    self.plans.len().saturating_sub(1)
                } else {
                    0
                };
                if next != self.plan_cursor {
                    self.plan_cursor = next;
                    self.load_selected(ctx);
                }
            }
            Focus::Items => {
                self.item_cursor = if to_end {
                    self.item_count().saturating_sub(1)
                } else {
                    0
                };
            }
        }
    }

    fn approve_selected(&mut self, ctx: &mut Ctx) -> Action {
        let Some(summary) = self.selected_summary() else {
            return Action::None;
        };
        let now = ctx.backend.now();
        match plan_status(summary, now) {
            PlanStatus::Pending => {
                *ctx.plan_hash = Some(summary.plan_hash.clone());
                Action::Goto(Screen::Approve)
            }
            PlanStatus::Approved => {
                ctx.info(text(ctx.lang, "tui.plan.already_approved"));
                Action::None
            }
            PlanStatus::Expired => {
                ctx.error(text(ctx.lang, "tui.plan.is_expired"));
                Action::None
            }
            PlanStatus::Applied => {
                ctx.info(text(ctx.lang, "tui.plan.already_applied"));
                Action::None
            }
        }
    }

    fn hide_expired(&mut self, ctx: &mut Ctx) {
        let Some(summary) = self.selected_summary() else {
            return;
        };
        let now = ctx.backend.now();
        if plan_status(summary, now) != PlanStatus::Expired {
            ctx.error(text(ctx.lang, "tui.plan.hide_expired_only"));
            return;
        }
        let hash = summary.plan_hash.clone();
        let code = hash.confirmation_code();
        self.hidden.insert(hash);
        self.plans.remove(self.plan_cursor);
        self.clamp_plan_cursor();
        if self.plans.is_empty() {
            self.focus = Focus::Plans;
        }
        self.load_selected(ctx);
        ctx.info(format(ctx.lang, "tui.plan.hidden", &[("code", &code)]));
    }

    // ----- rendering -----

    fn render_plan_list(&self, frame: &mut Frame, area: Rect, app: &App, now: Timestamp) {
        let (theme, lang) = (&app.theme, app.lang);
        let title = format(
            lang,
            "tui.plan.list_title",
            &[("count", &self.plans.len().to_string())],
        );
        let border = if self.focus == Focus::Plans {
            theme.accent()
        } else {
            theme.dim()
        };
        let block = Block::bordered()
            .title(Line::styled(format!(" {title} "), theme.bold()))
            .border_style(border);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        // Each plan occupies 2 rows in the left list.
        let visible_plans = (inner.height as usize / 2).max(1);
        let mut offset = self.plan_offset.get();
        if self.plan_cursor < offset {
            offset = self.plan_cursor;
        } else if self.plan_cursor >= offset + visible_plans {
            offset = self.plan_cursor + 1 - visible_plans;
        }
        self.plan_offset.set(offset);

        let w = inner.width as usize;
        let mut lines: Vec<Line> = Vec::new();
        for (idx, summary) in self
            .plans
            .iter()
            .enumerate()
            .skip(offset)
            .take(visible_plans)
        {
            let status = plan_status(summary, now);
            let short = short_hash(&summary.plan_hash, SHORT_HASH_LIST);
            let status_label = short_status_label(lang, status);
            let status_style = status_style(theme, status);
            let status_w = status_label.chars().count();
            let hash_w = w.saturating_sub(status_w + 1);

            let mut line1 = Line::from(vec![
                Span::styled(widgets::fit(&short, hash_w), theme.bold()),
                Span::raw(" "),
                Span::styled(status_label, status_style),
            ]);

            let count_str = item_count_label(lang, summary.items);
            let size_str = widgets::size_label(summary.bytes_reclaimable, summary.estimate);
            let size_w = size_str.chars().count();
            let count_w = w.saturating_sub(size_w + 2);
            let mut line2 = Line::from(vec![
                Span::styled(
                    format!("  {}", widgets::fit(&count_str, count_w)),
                    theme.dim(),
                ),
                Span::styled(size_str, theme.dim()),
            ]);

            if idx == self.plan_cursor {
                if self.focus == Focus::Plans {
                    line1 = line1.patch_style(theme.cursor());
                    line2 = line2.patch_style(theme.cursor());
                } else {
                    line1 = line1.patch_style(theme.bold());
                }
            }
            lines.push(line1);
            if lines.len() < inner.height as usize {
                lines.push(line2);
            }
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn render_detail(&self, frame: &mut Frame, area: Rect, app: &App, now: Timestamp) {
        let (theme, lang) = (&app.theme, app.lang);
        let Some(summary) = self.selected_summary() else {
            return;
        };
        let short = short_hash(&summary.plan_hash, SHORT_HASH_DETAIL);
        let title = format(lang, "tui.plan.detail_title", &[("hash", &short)]);
        let border = if self.focus == Focus::Items {
            theme.accent()
        } else {
            theme.dim()
        };
        let block = Block::bordered()
            .title(Line::styled(format!(" {title} "), theme.bold()))
            .border_style(border);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        if inner.width == 0 || inner.height == 0 {
            return;
        }

        let meta_lines = self.meta_lines(app, summary, now);
        let meta_h = widgets::wrapped_height(&meta_lines, inner.width).min(inner.height);
        let [meta_area, sep_area, items_area] = Layout::vertical([
            Constraint::Length(meta_h),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(inner);

        frame.render_widget(
            Paragraph::new(meta_lines).wrap(Wrap { trim: false }),
            meta_area,
        );

        if sep_area.height > 0 {
            let rule = "─".repeat(sep_area.width as usize);
            frame.render_widget(Paragraph::new(Line::styled(rule, theme.dim())), sep_area);
        }

        if items_area.height == 0 {
            return;
        }
        match &self.detail {
            Some(Ok(plan)) => self.render_items(frame, items_area, app, plan),
            Some(Err(detail)) => {
                let msg = format(lang, "tui.plan.load_failed", &[("detail", detail)]);
                frame.render_widget(
                    Paragraph::new(Line::styled(msg, theme.danger())).wrap(Wrap { trim: true }),
                    items_area,
                );
            }
            None => {}
        }
    }

    fn meta_lines(&self, app: &App, summary: &PlanSummary, now: Timestamp) -> Vec<Line<'static>> {
        let (theme, lang) = (&app.theme, app.lang);
        let short = short_hash(&summary.plan_hash, SHORT_HASH_DETAIL);
        let created = format_local_time(
            summary.created_at,
            app.backend.tz_offset_secs(summary.created_at),
        );
        let expires_local = format_local_time(
            summary.expires_at,
            app.backend.tz_offset_secs(summary.expires_at),
        );
        let rel = format_relative(now, summary.expires_at, lang);
        let expires = format!("{expires_local} ({rel})");

        let status = plan_status(summary, now);
        let status_text = full_status_label(lang, status);

        let items_str = item_count_label(lang, summary.items);
        let size_str = widgets::size_label(summary.bytes_reclaimable, summary.estimate);
        let mut totals_str = format(
            lang,
            "tui.plan.totals",
            &[("items", &items_str), ("reclaimable", &size_str)],
        );
        if summary.estimate {
            totals_str.push(' ');
            totals_str.push_str(&text(lang, "tui.plan.estimate_legend"));
        }

        let lines = vec![
            meta_line(
                theme,
                &text(lang, "tui.plan.field_hash"),
                &short,
                theme.bold(),
            ),
            meta_line(
                theme,
                &text(lang, "tui.plan.field_created"),
                &created,
                theme.normal(),
            ),
            meta_line(
                theme,
                &text(lang, "tui.plan.field_expires"),
                &expires,
                if status == PlanStatus::Expired {
                    theme.danger()
                } else {
                    theme.normal()
                },
            ),
            meta_line(
                theme,
                &text(lang, "tui.plan.field_status"),
                &status_text,
                status_style(theme, status),
            ),
            meta_line(
                theme,
                &text(lang, "tui.plan.field_totals"),
                &totals_str,
                theme.bold(),
            ),
        ];
        lines
    }

    fn render_items(&self, frame: &mut Frame, area: Rect, app: &App, plan: &Plan) {
        let (theme, lang) = (&app.theme, app.lang);
        let width = area.width as usize;
        let height = area.height as usize;
        if width == 0 || height == 0 {
            return;
        }

        let path_w = width.saturating_sub(PREFIX_W + RISK_W + SIZE_W + 1).max(6);

        let mut all_lines: Vec<Line> = Vec::new();
        let mut selected_range = (0usize, 0usize);

        for (idx, plan_item) in plan.items.iter().enumerate() {
            let start = all_lines.len();
            let block = render_item_block(
                plan_item,
                theme,
                lang,
                app.home.as_deref(),
                width,
                path_w,
                self.focus == Focus::Items && idx == self.item_cursor,
            );
            all_lines.extend(block);
            let end = all_lines.len();
            if idx == self.item_cursor {
                selected_range = (start, end);
            }
        }

        let mut offset = self.item_offset.get();
        if self.focus == Focus::Items {
            let (sel_start, sel_end) = selected_range;
            if sel_start < offset {
                offset = sel_start;
            } else if sel_end > offset + height {
                offset = sel_end.saturating_sub(height);
            }
        } else {
            offset = offset.min(all_lines.len().saturating_sub(height));
        }
        self.item_offset.set(offset);

        let visible: Vec<Line> = all_lines.into_iter().skip(offset).take(height).collect();
        frame.render_widget(Paragraph::new(visible), area);
    }
}

impl ScreenView for PlanScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        if let Load::Failed(detail) = &self.load {
            let msg = format(lang, "tui.plan.failed", &[("detail", detail)]);
            let r = widgets::centered(area, area.width, 3);
            frame.render_widget(
                Paragraph::new(Line::styled(msg, theme.danger()))
                    .centered()
                    .wrap(Wrap { trim: true }),
                r,
            );
            return;
        }
        if self.plans.is_empty() {
            let r = widgets::centered(area, area.width, 3);
            frame.render_widget(
                Paragraph::new(Line::styled(text(lang, "tui.plan.empty"), theme.dim()))
                    .centered()
                    .wrap(Wrap { trim: true }),
                r,
            );
            return;
        }

        let left_w = (area.width / 3).clamp(22, 25).min(area.width);
        let [left, right] =
            Layout::horizontal([Constraint::Length(left_w), Constraint::Min(0)]).areas(area);
        let now = app.backend.now();
        self.render_plan_list(frame, left, app, now);
        self.render_detail(frame, right, app, now);
    }

    fn handle_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Unhandled;
        }
        match key.code {
            KeyCode::Char('r') => {
                self.reload(ctx, false);
                Action::None
            }
            KeyCode::Down | KeyCode::Char('j') if !self.plans.is_empty() => {
                self.move_cursor(1, ctx);
                Action::None
            }
            KeyCode::Up | KeyCode::Char('k') if !self.plans.is_empty() => {
                self.move_cursor(-1, ctx);
                Action::None
            }
            KeyCode::PageDown if !self.plans.is_empty() => {
                self.move_cursor(10, ctx);
                Action::None
            }
            KeyCode::PageUp if !self.plans.is_empty() => {
                self.move_cursor(-10, ctx);
                Action::None
            }
            KeyCode::Home | KeyCode::Char('g') if !self.plans.is_empty() => {
                self.jump_cursor(false, ctx);
                Action::None
            }
            KeyCode::End | KeyCode::Char('G') if !self.plans.is_empty() => {
                self.jump_cursor(true, ctx);
                Action::None
            }
            KeyCode::Left | KeyCode::Char('h') if !self.plans.is_empty() => {
                self.focus = Focus::Plans;
                Action::None
            }
            KeyCode::Right | KeyCode::Char('l') if !self.plans.is_empty() => {
                self.focus = Focus::Items;
                Action::None
            }
            KeyCode::Enter if !self.plans.is_empty() => self.approve_selected(ctx),
            KeyCode::Char('d') if !self.plans.is_empty() => {
                self.hide_expired(ctx);
                Action::None
            }
            _ => Action::Unhandled,
        }
    }

    fn on_enter(&mut self, ctx: &mut Ctx) {
        self.reload(ctx, true);
    }

    fn hints(&self) -> Vec<Hint> {
        if self.plans.is_empty() {
            return vec![("r", "tui.plan.hint_reload")];
        }
        vec![
            ("Left/Right", "tui.plan.hint_focus"),
            ("Enter", "tui.plan.hint_approve"),
            ("r", "tui.plan.hint_reload"),
            ("d", "tui.plan.hint_hide"),
        ]
    }

    fn help_keys(&self) -> Vec<Hint> {
        vec![
            ("Up Down j k", "tui.help.move"),
            ("Left Right h l", "tui.plan.help_focus"),
            ("Enter", "tui.plan.help_approve"),
            ("r", "tui.plan.help_reload"),
            ("d", "tui.plan.help_hide"),
        ]
    }
}

fn render_item_block(
    plan_item: &PlanItem,
    theme: &Theme,
    lang: Lang,
    home: Option<&str>,
    width: usize,
    path_w: usize,
    highlighted: bool,
) -> Vec<Line<'static>> {
    let item = &plan_item.item;
    let undoable = plan_item.action.undoable();
    let prefix = if undoable {
        Span::raw("  ")
    } else {
        Span::styled("! ", theme.danger())
    };
    let path = widgets::shorten_path(&item.path, home, path_w);
    let mut header = Line::from(vec![
        prefix,
        Span::styled(widgets::fit(&path, path_w), theme.normal()),
        Span::raw(" "),
        Span::styled(
            widgets::fit(&text(lang, &item.risk.label_key()), RISK_W),
            theme.risk(item.risk),
        ),
        Span::styled(
            widgets::fit_right(
                &widgets::size_label(item.bytes.bytes_reclaimable, item.bytes.estimate),
                SIZE_W,
            ),
            theme.normal(),
        ),
    ]);
    if highlighted {
        header = header.patch_style(theme.cursor());
    }

    let mut lines = vec![header];
    let sub_w = width.saturating_sub(4);

    if let PlanAction::NativeCommand { program, args } = &plan_item.action {
        let mut command = program.clone();
        for arg in args {
            command.push(' ');
            command.push_str(arg);
        }
        let warn = format(lang, "tui.plan.not_undoable", &[("command", &command)]);
        lines.push(Line::styled(
            format!("    {}", widgets::fit(&format!("[{warn}]"), sub_w)),
            theme.danger(),
        ));
    }

    let reason = text(lang, &item.reason_key);
    if !reason.is_empty() {
        lines.push(Line::styled(
            format!("    {}", widgets::fit(&reason, sub_w)),
            theme.dim(),
        ));
    }

    if let Some(cost_key) = item.cost_key.as_deref() {
        let cost = format(
            lang,
            "tui.plan.cost_prefix",
            &[("cost", &text(lang, cost_key))],
        );
        lines.push(Line::styled(
            format!("    {}", widgets::fit(&cost, sub_w)),
            theme.warn(),
        ));
    }

    lines
}

fn meta_line(
    theme: &Theme,
    label: &str,
    value: &str,
    value_style: ratatui::style::Style,
) -> Line<'static> {
    Line::from(vec![
        Span::styled(widgets::fit(label, LABEL_W), theme.dim()),
        Span::styled(value.to_owned(), value_style),
    ])
}

fn plan_status(summary: &PlanSummary, now: Timestamp) -> PlanStatus {
    match summary.status {
        PlanStatus::Applied => PlanStatus::Applied,
        _ if now >= summary.expires_at => PlanStatus::Expired,
        other => other,
    }
}

fn status_style(theme: &Theme, status: PlanStatus) -> ratatui::style::Style {
    match status {
        PlanStatus::Pending => theme.warn(),
        PlanStatus::Approved => theme.ok(),
        PlanStatus::Expired => theme.danger(),
        PlanStatus::Applied => theme.ok(),
    }
}

fn full_status_label(lang: Lang, status: PlanStatus) -> String {
    let key = match status {
        PlanStatus::Pending => "tui.plan.status_pending",
        PlanStatus::Approved => "tui.plan.status_approved",
        PlanStatus::Expired => "tui.plan.status_expired",
        PlanStatus::Applied => "tui.plan.status_applied",
    };
    text(lang, key)
}

fn short_status_label(lang: Lang, status: PlanStatus) -> String {
    let key = match status {
        PlanStatus::Pending => "tui.plan.status_short_pending",
        PlanStatus::Approved => "tui.plan.status_short_approved",
        PlanStatus::Expired => "tui.plan.status_short_expired",
        PlanStatus::Applied => "tui.plan.status_short_applied",
    };
    text(lang, key)
}

fn item_count_label(lang: Lang, count: u64) -> String {
    if count == 1 {
        text(lang, "tui.plan.item_count_one")
    } else {
        format(
            lang,
            "tui.plan.item_count",
            &[("count", &count.to_string())],
        )
    }
}

fn short_hash(hash: &PlanHash, len: usize) -> String {
    hash.as_str().chars().take(len).collect()
}

/// Formats `ts` shifted by `offset_secs` as local `YYYY-MM-DD HH:MM`.
fn format_local_time(ts: Timestamp, offset_secs: i64) -> String {
    let secs = ts.unix_ms().div_euclid(1000).saturating_add(offset_secs);
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    let hour = sec_of_day / 3600;
    let minute = (sec_of_day % 3600) / 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

/// Relative expiry text from `now` until `expires_at`, e.g. `in 23 h`.
fn format_relative(now: Timestamp, expires_at: Timestamp, lang: Lang) -> String {
    if expires_at <= now {
        return text(lang, "tui.plan.rel_expired");
    }
    let rem_mins = (expires_at.unix_ms() - now.unix_ms()) / 60_000;
    if rem_mins >= 60 {
        format(
            lang,
            "tui.plan.rel_hours",
            &[("hours", &(rem_mins / 60).to_string())],
        )
    } else if rem_mins >= 1 {
        format(
            lang,
            "tui.plan.rel_mins",
            &[("mins", &rem_mins.to_string())],
        )
    } else {
        text(lang, "tui.plan.rel_soon")
    }
}
