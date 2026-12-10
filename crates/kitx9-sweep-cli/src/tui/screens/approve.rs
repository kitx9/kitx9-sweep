//! The Approve screen: a human reads a plan and retypes its confirmation
//! code to approve it, then may apply it.
//!
//! * The code (the first four hex characters of the plan hash, uppercased,
//!   as in TTY approval) is shown next to the input; the input itself is
//!   never prefilled, so the human must type it.
//! * Three wrong codes lock the plan until the TUI restarts; the engine's
//!   `ApprovalAttempts` counts them, as it does for the desktop app.
//! * Applying a plan that is not (or no longer) approved shows the
//!   `pending@1` document as "waiting for approval", not as an error.
//! * [`TuiApprover`] is private to this module: nothing else in the TUI can
//!   approve.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{
    ApplyReport, Approval, ApprovedBy, PendingApproval, Plan, PlanAction, PlanHash, RunOutcome,
    Timestamp,
};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortResult};
use kitx9_sweep_engine::usecases::apply::ApplyOutcome;
use kitx9_sweep_engine::usecases::attempts::{AttemptStatus, MAX_WRONG_CODES};
use kitx9_sweep_engine::usecases::plan::{PlanStatus, PlanSummary, StoredPlan};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::tui::app::{Action, App, AppEvent, Ctx, Screen, ScreenView};
use crate::tui::widgets::{self, Hint};

/// Length of the confirmation code.
const CODE_LEN: usize = 4;
/// Lines the footer uses below the plan.
const FOOTER_H: u16 = 5;

/// Approves when the typed text is the plan's confirmation code. Built only
/// by [`ApproveScreen`] for one submission; it holds what the human typed
/// and nothing else, so it can never answer for them.
struct TuiApprover {
    typed: String,
    denied: AtomicBool,
}

impl TuiApprover {
    fn new(typed: &str) -> Self {
        Self {
            typed: typed.to_owned(),
            denied: AtomicBool::new(false),
        }
    }

    /// Whether the last request failed because the code was wrong.
    fn was_denied(&self) -> bool {
        self.denied.load(Ordering::SeqCst)
    }
}

impl Approver for TuiApprover {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        if !plan.plan_hash.matches_code(&self.typed) {
            self.denied.store(true, Ordering::SeqCst);
            return Ok(ApprovalDecision::Denied);
        }
        Ok(ApprovalDecision::Approved(Approval::new(
            plan.plan_hash.clone(),
            ApprovedBy::Tui,
            now,
            plan.expires_at,
        )))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No plan chosen: the picker (or its empty state).
    Picker,
    /// Waiting for the code.
    Entry,
    Locked,
    Expired,
    AlreadyApplied,
    Approved,
    Applying,
    Report,
}

#[derive(Debug)]
pub struct ApproveScreen {
    /// Plans a human can still act on, for the picker.
    pending: Vec<PlanSummary>,
    cursor: usize,
    current: Option<StoredPlan>,
    /// The engine clock when the plans were read.
    now: Timestamp,
    input: String,
    /// The last submission was a wrong code.
    wrong: bool,
    /// The engine's wrong-code count for the current plan.
    attempt: AttemptStatus,
    applying: bool,
    apply_error: Option<String>,
    /// The last apply found the current plan waiting for approval.
    waiting: Option<PendingApproval>,
    reports: HashMap<String, ApplyReport>,
    scroll: Cell<usize>,
}

impl Default for ApproveScreen {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
            cursor: 0,
            current: None,
            now: Timestamp::from_unix_ms(0),
            input: String::new(),
            wrong: false,
            attempt: AttemptStatus {
                attempts_left: MAX_WRONG_CODES,
                locked: false,
            },
            applying: false,
            apply_error: None,
            waiting: None,
            reports: HashMap::new(),
            scroll: Cell::new(0),
        }
    }
}

impl ApproveScreen {
    /// Reloads the plan list and the chosen plan from the store.
    fn refresh(&mut self, ctx: &mut Ctx) {
        self.now = ctx.backend.now();
        self.pending = match ctx.backend.list_plans() {
            Ok(v) => v
                .into_iter()
                .filter(|v| matches!(v.status, PlanStatus::Pending | PlanStatus::Approved(_)))
                .collect(),
            Err(e) => {
                ctx.error(e.to_string());
                Vec::new()
            }
        };
        self.cursor = self.cursor.min(self.pending.len().saturating_sub(1));
        self.current = None;
        if let Some(hash) = ctx.plan_hash.clone() {
            self.attempt = ctx.backend.approval_attempts(&hash);
            if self.waiting.as_ref().is_some_and(|w| w.plan_hash != hash) {
                self.waiting = None;
            }
            match ctx.backend.stored_plan(&hash) {
                Ok(view) => self.current = Some(view),
                Err(e) => {
                    ctx.error(format(
                        ctx.lang,
                        "tui.approve.load_failed",
                        &[("detail", &e.to_string())],
                    ));
                    *ctx.plan_hash = None;
                }
            }
        }
        self.reset_entry();
    }

    fn reset_entry(&mut self) {
        self.input.clear();
        self.wrong = false;
        self.scroll.set(0);
    }

    /// Re-reads the current plan so the screen shows what the store holds.
    fn reload_current(&mut self, ctx: &mut Ctx, hash: &PlanHash) {
        self.now = ctx.backend.now();
        self.attempt = ctx.backend.approval_attempts(hash);
        if let Ok(view) = ctx.backend.stored_plan(hash)
            && self.current.as_ref().map(|v| &v.plan.plan_hash) == Some(hash)
        {
            self.current = Some(view);
        }
    }

    fn phase(&self) -> Phase {
        let Some(view) = &self.current else {
            return Phase::Picker;
        };
        let hash = view.plan.plan_hash.as_str();
        match &view.status {
            PlanStatus::Applied(_) if self.reports.contains_key(hash) => Phase::Report,
            PlanStatus::Applied(_) => Phase::AlreadyApplied,
            PlanStatus::Expired => Phase::Expired,
            PlanStatus::Approved(_) if self.applying => Phase::Applying,
            PlanStatus::Approved(_) => Phase::Approved,
            PlanStatus::Pending if self.attempt.locked => Phase::Locked,
            PlanStatus::Pending => Phase::Entry,
        }
    }

    fn open_selected(&mut self, ctx: &mut Ctx) {
        let Some(summary) = self.pending.get(self.cursor) else {
            return;
        };
        *ctx.plan_hash = Some(summary.plan_hash.clone());
        self.refresh(ctx);
    }

    fn back_to_picker(&mut self, ctx: &mut Ctx) {
        *ctx.plan_hash = None;
        self.refresh(ctx);
    }

    fn submit(&mut self, ctx: &mut Ctx) {
        let Some(hash) = self.current.as_ref().map(|v| v.plan.plan_hash.clone()) else {
            return;
        };
        if self.input.chars().count() < CODE_LEN {
            ctx.error(text(ctx.lang, "tui.approve.incomplete"));
            return;
        }
        let approver = TuiApprover::new(&self.input);
        let result = ctx.backend.approve(&hash, &approver);
        self.input.clear();
        match result {
            Ok(_) => {
                self.wrong = false;
                self.waiting = None;
                self.reload_current(ctx, &hash);
            }
            Err(_) if approver.was_denied() => {
                // The engine counted the wrong code.
                self.wrong = true;
                self.attempt = ctx.backend.approval_attempts(&hash);
            }
            Err(e) => {
                self.reload_current(ctx, &hash);
                if !self.attempt.locked {
                    ctx.error(format(
                        ctx.lang,
                        "tui.approve.approve_failed",
                        &[("detail", &e.to_string())],
                    ));
                }
            }
        }
    }

    /// Applies the approved plan on a background thread.
    fn apply(&mut self, ctx: &mut Ctx) {
        if self.phase() != Phase::Approved {
            return;
        }
        let Some(hash) = self.current.as_ref().map(|v| v.plan.plan_hash.clone()) else {
            return;
        };
        self.applying = true;
        self.apply_error = None;
        ctx.spawn(move |backend| {
            let result = backend.apply(&hash);
            AppEvent::ApplyDone(hash, result)
        });
    }

    fn scroll_by(&self, delta: isize) {
        self.scroll
            .set(self.scroll.get().saturating_add_signed(delta));
    }

    #[cfg(test)]
    pub fn typed_for_test(&self) -> &str {
        &self.input
    }
}

fn command_line(program: &str, args: &[String]) -> String {
    let mut s = program.to_owned();
    for a in args {
        s.push(' ');
        s.push_str(a);
    }
    s
}

impl ApproveScreen {
    fn render_picker(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        if self.pending.is_empty() {
            let r = widgets::centered(area, area.width, 3);
            frame.render_widget(
                Paragraph::new(Line::styled(
                    text(lang, "tui.approve.no_plans"),
                    theme.dim(),
                ))
                .centered()
                .wrap(Wrap { trim: true }),
                r,
            );
            return;
        }
        let mut lines = vec![
            Line::styled(text(lang, "tui.approve.picker_title"), theme.bold()),
            Line::default(),
        ];
        let height = (area.height as usize).saturating_sub(2).max(1);
        let offset = (self.cursor + 1).saturating_sub(height);
        for (i, v) in self.pending.iter().enumerate().skip(offset).take(height) {
            let state = match v.status {
                PlanStatus::Approved(_) => text(lang, "tui.approve.state_approved"),
                _ => text(lang, "tui.approve.state_pending"),
            };
            let row = format(
                lang,
                "tui.approve.picker_row",
                &[
                    ("hash", &v.plan_hash.short()),
                    ("items", &v.items.to_string()),
                    ("size", &display::size(v.bytes_reclaimable)),
                    ("duration", &display::duration(lang, self.now, v.expires_at)),
                    ("state", &state),
                ],
            );
            let style = if i == self.cursor {
                theme.cursor()
            } else {
                theme.normal()
            };
            lines.push(Line::styled(format!(" {row}"), style));
        }
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn render_plan(&self, frame: &mut Frame, area: Rect, app: &App, view: &StoredPlan) {
        let (theme, lang) = (&app.theme, app.lang);
        let plan = &view.plan;
        let [head, list, foot] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Min(0),
            Constraint::Length(FOOTER_H),
        ])
        .areas(area);

        let summary = format(
            lang,
            "tui.approve.summary",
            &[
                ("items", &plan.totals.items.to_string()),
                (
                    "reclaimable",
                    &display::size(plan.totals.bytes.bytes_reclaimable),
                ),
                ("logical", &display::size(plan.totals.bytes.bytes_logical)),
                (
                    "duration",
                    &display::duration(lang, self.now, plan.expires_at),
                ),
            ],
        );
        frame.render_widget(
            Paragraph::new(vec![
                Line::styled(
                    format(
                        lang,
                        "tui.approve.title",
                        &[("hash", &plan.plan_hash.short())],
                    ),
                    theme.bold(),
                ),
                Line::raw(summary),
            ]),
            head,
        );

        self.render_items(frame, list, app, plan);
        self.render_footer(frame, foot, app, view);
    }

    /// Not-undoable items first, with a warning, then the trash moves.
    fn render_items(&self, frame: &mut Frame, area: Rect, app: &App, plan: &Plan) {
        let (theme, lang) = (&app.theme, app.lang);
        let width = area.width as usize;
        let mut lines: Vec<Line> = Vec::new();
        let (irreversible, reversible): (Vec<_>, Vec<_>) =
            plan.items.iter().partition(|p| !p.action.undoable());
        let row = |p: &kitx9_sweep_core::PlanItem| {
            let path_w = width.saturating_sub(2 + 11 + 13 + 1).max(8);
            let mut spans = vec![
                Span::raw("  "),
                Span::raw(widgets::fit_right(
                    &display::size(p.item.bytes.bytes_reclaimable),
                    10,
                )),
                Span::raw(" "),
                widgets::risk_badge(theme, lang, p.item.risk),
            ];
            let pad = 13usize.saturating_sub(text(lang, &p.item.risk.label_key()).chars().count());
            spans.push(Span::raw(" ".repeat(pad.max(1))));
            let shown = match &p.action {
                PlanAction::NativeCommand { program, args } => command_line(program, args),
                PlanAction::Trash => {
                    widgets::shorten_path(&p.item.path, app.home.as_deref(), path_w)
                }
            };
            spans.push(Span::raw(widgets::fit(&shown, path_w)));
            Line::from(spans)
        };
        if !irreversible.is_empty() {
            lines.push(Line::styled(
                format(
                    lang,
                    "tui.approve.not_undoable",
                    &[("count", &irreversible.len().to_string())],
                ),
                theme.danger(),
            ));
            lines.extend(irreversible.iter().map(|p| row(p)));
        }
        if !reversible.is_empty() {
            lines.push(Line::styled(
                format(
                    lang,
                    "tui.approve.undoable",
                    &[("count", &reversible.len().to_string())],
                ),
                theme.bold(),
            ));
            lines.extend(reversible.iter().map(|p| row(p)));
        }
        let max_scroll = lines.len().saturating_sub(area.height as usize);
        let offset = self.scroll.get().min(max_scroll);
        self.scroll.set(offset);
        frame.render_widget(
            Paragraph::new(lines.into_iter().skip(offset).collect::<Vec<_>>()),
            area,
        );
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect, app: &App, view: &StoredPlan) {
        let (theme, lang) = (&app.theme, app.lang);
        let mut lines: Vec<Line> = Vec::new();
        match self.phase() {
            Phase::Entry => {
                let code = view.plan.plan_hash.confirmation_code();
                lines.push(Line::styled(
                    format(lang, "tui.approve.prompt", &[("code", &code)]),
                    theme.normal(),
                ));
                let mut boxed = self.input.clone();
                while boxed.chars().count() < CODE_LEN {
                    boxed.push('_');
                }
                lines.push(Line::from(vec![
                    Span::raw(format!("{} ", text(lang, "tui.approve.code_label"))),
                    Span::styled(format!("[ {boxed} ]"), theme.accent()),
                ]));
                if self.wrong {
                    let left = self.attempt.attempts_left;
                    lines.push(Line::styled(
                        format(lang, "tui.approve.wrong", &[("left", &left.to_string())]),
                        theme.danger(),
                    ));
                } else if let Some(doc) = &self.waiting {
                    lines.push(Line::styled(
                        format(
                            lang,
                            "tui.approve.waiting",
                            &[("code", &doc.confirmation_code), ("how", &doc.how)],
                        ),
                        theme.warn(),
                    ));
                }
            }
            Phase::Locked => lines.push(Line::styled(
                text(lang, "tui.approve.locked"),
                theme.danger(),
            )),
            Phase::Expired => lines.push(Line::styled(
                text(lang, "tui.approve.expired"),
                theme.danger(),
            )),
            Phase::AlreadyApplied => {
                let run = match &view.status {
                    PlanStatus::Applied(r) => r.0.clone(),
                    _ => String::new(),
                };
                lines.push(Line::styled(
                    format(lang, "tui.approve.already_applied", &[("run", &run)]),
                    theme.warn(),
                ));
            }
            Phase::Approved | Phase::Applying => {
                if let PlanStatus::Approved(a) = &view.status {
                    lines.push(Line::styled(
                        format(
                            lang,
                            "tui.approve.approved",
                            &[
                                ("by", &String::from(a.by)),
                                (
                                    "at",
                                    &display::local_time(a.at, app.backend.tz_offset_secs(a.at)),
                                ),
                                ("duration", &display::duration(lang, self.now, a.expires_at)),
                            ],
                        ),
                        theme.ok(),
                    ));
                }
                if self.phase() == Phase::Applying {
                    lines.push(Line::styled(
                        format!(
                            "{} {}",
                            widgets::spinner(app.tick),
                            text(lang, "tui.approve.applying")
                        ),
                        theme.accent(),
                    ));
                } else {
                    lines.push(Line::raw(text(lang, "tui.approve.next_step")));
                }
                if let Some(detail) = &self.apply_error {
                    lines.push(Line::styled(
                        format(lang, "tui.approve.apply_failed", &[("detail", detail)]),
                        theme.danger(),
                    ));
                }
            }
            Phase::Picker | Phase::Report => {}
        }
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: true }), area);
    }

    fn render_report(&self, frame: &mut Frame, area: Rect, app: &App, report: &ApplyReport) {
        let (theme, lang) = (&app.theme, app.lang);
        let hash = self
            .current
            .as_ref()
            .map(|v| v.plan.plan_hash.short())
            .unwrap_or_default();
        let mut lines = vec![
            Line::styled(
                format(lang, "tui.approve.report_title", &[("hash", &hash)]),
                theme.bold(),
            ),
            Line::default(),
            Line::from(vec![
                Span::raw(text(lang, "tui.approve.freed_now")),
                Span::styled(format!(" {}", display::size(report.freed_now)), theme.ok()),
            ]),
            Line::from(vec![
                Span::raw(text(lang, "tui.approve.pending_trash")),
                Span::styled(
                    format!(" {}", display::size(report.pending_trash)),
                    theme.warn(),
                ),
            ]),
            Line::raw(format(
                lang,
                "tui.approve.skipped",
                &[("count", &report.skipped.len().to_string())],
            )),
        ];
        for e in &report.skipped {
            let why = match &e.outcome {
                RunOutcome::Skipped { reason } => format!("{reason:?}"),
                RunOutcome::Failed { code } => code.clone(),
                _ => String::new(),
            };
            lines.push(Line::styled(
                format!(
                    "  {} ({why})",
                    widgets::shorten_path(
                        &e.path,
                        app.home.as_deref(),
                        (area.width as usize).saturating_sub(24).max(8)
                    )
                ),
                theme.dim(),
            ));
        }
        lines.push(Line::default());
        lines.push(Line::raw(format(
            lang,
            "tui.approve.run_id",
            &[("run", &report.run_id.0)],
        )));
        lines.push(Line::styled(
            text(lang, "tui.approve.go_runs"),
            theme.accent(),
        ));
        frame.render_widget(Paragraph::new(lines), area);
    }
}

impl ScreenView for ApproveScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        match (&self.current, self.phase()) {
            (Some(view), Phase::Report) => {
                if let Some(report) = self.reports.get(view.plan.plan_hash.as_str()) {
                    self.render_report(frame, area, app, report);
                }
            }
            (Some(view), _) => self.render_plan(frame, area, app, view),
            (None, _) => self.render_picker(frame, area, app),
        }
    }

    fn handle_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Unhandled;
        }
        match self.phase() {
            Phase::Picker => match key.code {
                KeyCode::Down | KeyCode::Char('j') => {
                    self.cursor = (self.cursor + 1).min(self.pending.len().saturating_sub(1));
                    Action::None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.cursor = self.cursor.saturating_sub(1);
                    Action::None
                }
                KeyCode::Enter => {
                    self.open_selected(ctx);
                    Action::None
                }
                _ => Action::Unhandled,
            },
            Phase::Entry => match key.code {
                // Every hex digit is part of the code here, so screens are
                // switched with Tab while a code is being typed.
                KeyCode::Char(c) if c.is_ascii_hexdigit() => {
                    if self.input.chars().count() < CODE_LEN {
                        self.input.push(c.to_ascii_uppercase());
                    }
                    Action::None
                }
                KeyCode::Backspace => {
                    self.input.pop();
                    Action::None
                }
                KeyCode::Enter => {
                    self.submit(ctx);
                    Action::None
                }
                KeyCode::Esc => {
                    if self.input.is_empty() {
                        self.back_to_picker(ctx);
                    } else {
                        self.input.clear();
                    }
                    Action::None
                }
                KeyCode::Down => {
                    self.scroll_by(1);
                    Action::None
                }
                KeyCode::Up => {
                    self.scroll_by(-1);
                    Action::None
                }
                _ => Action::Unhandled,
            },
            Phase::Locked | Phase::Expired | Phase::AlreadyApplied => match key.code {
                KeyCode::Esc => {
                    self.back_to_picker(ctx);
                    Action::None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.scroll_by(1);
                    Action::None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.scroll_by(-1);
                    Action::None
                }
                _ => Action::Unhandled,
            },
            Phase::Approved | Phase::Applying => match key.code {
                KeyCode::Char('a') => {
                    self.apply(ctx);
                    Action::None
                }
                KeyCode::Esc => {
                    self.back_to_picker(ctx);
                    Action::None
                }
                KeyCode::Down | KeyCode::Char('j') => {
                    self.scroll_by(1);
                    Action::None
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    self.scroll_by(-1);
                    Action::None
                }
                _ => Action::Unhandled,
            },
            Phase::Report => match key.code {
                KeyCode::Char('r') | KeyCode::Enter => Action::Goto(Screen::Runs),
                KeyCode::Esc => {
                    self.back_to_picker(ctx);
                    Action::None
                }
                _ => Action::Unhandled,
            },
        }
    }

    fn on_event(&mut self, event: &AppEvent, ctx: &mut Ctx) {
        let AppEvent::ApplyDone(hash, result) = event else {
            return;
        };
        self.applying = false;
        match result {
            Ok(ApplyOutcome::Applied(report)) => {
                self.reports.insert(hash.0.clone(), report.clone());
                self.apply_error = None;
                self.waiting = None;
            }
            // Not an error: the plan is waiting for a human approval again.
            Ok(ApplyOutcome::PendingApproval(doc)) => {
                self.apply_error = None;
                self.waiting = Some(doc.clone().localized(ctx.lang));
            }
            Err(e) => self.apply_error = Some(e.to_string()),
        }
        self.reload_current(ctx, hash);
    }

    fn on_enter(&mut self, ctx: &mut Ctx) {
        self.refresh(ctx);
    }

    fn hints(&self) -> Vec<Hint> {
        match self.phase() {
            Phase::Picker => vec![
                ("Up Down", "tui.approve.hint_move"),
                ("Enter", "tui.approve.hint_open"),
            ],
            Phase::Entry => vec![
                ("Enter", "tui.approve.hint_submit"),
                ("Esc", "tui.approve.hint_back"),
                ("Tab", "tui.approve.hint_screens"),
            ],
            Phase::Locked | Phase::Expired | Phase::AlreadyApplied => {
                vec![("Esc", "tui.approve.hint_back")]
            }
            Phase::Approved => vec![("a", "tui.hint.apply"), ("Esc", "tui.approve.hint_back")],
            Phase::Applying => Vec::new(),
            Phase::Report => vec![("r", "tui.approve.hint_runs")],
        }
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::{Bytes, Category, Item, ItemId, Os, PlanItem, Risk, RuleId};

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix_ms(1_796_515_200_000);

    fn plan() -> Plan {
        let item = Item {
            id: ItemId::from_path("/home/u/.cache/a"),
            path: "/home/u/.cache/a".into(),
            category: Category::Node,
            risk: Risk::Regenerable,
            rule: RuleId::new("node.npm-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 10,
                estimate: false,
            },
            reason_key: "rule.node.npm-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        };
        Plan::new(
            Os::Linux,
            NOW,
            vec![PlanItem {
                item,
                action: PlanAction::Trash,
            }],
        )
    }

    #[test]
    fn approver_accepts_only_the_code_and_marks_tui() {
        let p = plan();
        let code = p.plan_hash.confirmation_code();
        let ok = TuiApprover::new(&code.to_lowercase());
        let ApprovalDecision::Approved(a) = ok.request(&p, NOW).unwrap() else {
            panic!("expected approval");
        };
        assert_eq!(a.by, ApprovedBy::Tui);
        assert_eq!(a.plan_hash, p.plan_hash);
        assert!(!ok.was_denied());

        let wrong = if code == "0000" { "1111" } else { "0000" };
        for typed in [wrong, "", p.plan_hash.as_str()] {
            let a = TuiApprover::new(typed);
            assert_eq!(a.request(&p, NOW).unwrap(), ApprovalDecision::Denied);
            assert!(a.was_denied());
        }
    }

    #[test]
    fn formats_durations() {
        assert_eq!(
            display::duration(kitx9_sweep_core::Lang::En, NOW, NOW.plus_hours(24)),
            "24 h 0 min"
        );
        assert_eq!(
            display::duration(kitx9_sweep_core::Lang::En, NOW.plus_hours(2), NOW),
            "<1 min"
        );
    }
}
