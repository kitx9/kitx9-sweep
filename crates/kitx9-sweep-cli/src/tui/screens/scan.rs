//! The Scan screen: scan results grouped by category, with checkboxes.
//!
//! * `user_data` items are never preselected; `protected` items never show.
//! * Only items the engine would plan can be toggled: the engine's
//!   selection exclusion (held, minimum age, a protected part, containing
//!   another item, …) locks the rest, so a ticked item never drops out of
//!   the plan unseen.
//! * `p` asks the engine to plan exactly the ticked ids.

use std::cell::Cell;
use std::collections::BTreeSet;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{Bytes, Category, Item, ItemId, Lang, Risk};
use kitx9_sweep_engine::usecases::plan::{Exclusion, Explanation};
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::tui::app::{Action, App, AppEvent, Ctx, Screen, ScreenView};
use crate::tui::backend::{BackendError, BackendResult, ScanEntry};
use crate::tui::theme::Theme;
use crate::tui::widgets::{self, Hint};

/// Width of the checkbox column (`[x] `).
const CHECK_W: usize = 4;
const RISK_W: usize = 12;
const SIZE_W: usize = 11;
/// The reason column appears from this terminal width on.
const REASON_MIN_TOTAL: u16 = 110;
const REASON_W: usize = 32;

#[derive(Debug, Clone)]
struct Entry {
    item: Item,
    selected: bool,
    /// Why the engine would not plan this item; `None` means the user may
    /// tick it.
    exclusion: Option<Exclusion>,
}

impl Entry {
    fn new(entry: ScanEntry) -> Self {
        let ScanEntry { item, exclusion } = entry;
        // `user_data` is never preselected, whatever the scan says.
        let selected = exclusion.is_none() && item.selected && item.risk != Risk::UserData;
        Self {
            item,
            selected,
            exclusion,
        }
    }

    fn selectable(&self) -> bool {
        self.exclusion.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Group(Category),
    Item(usize),
}

#[derive(Debug, Default)]
enum Load {
    #[default]
    Idle,
    Scanning,
    Ready,
    Failed(String),
}

#[derive(Debug)]
struct ExplainPanel {
    path: String,
    result: Result<Explanation, String>,
}

#[derive(Debug, Default)]
pub struct ScanScreen {
    load: Load,
    entries: Vec<Entry>,
    collapsed: BTreeSet<Category>,
    filter: String,
    /// The filter box has focus: keys are text.
    filtering: bool,
    cursor: usize,
    /// First visible row; render keeps the cursor inside the window.
    offset: Cell<usize>,
    explain: Option<ExplainPanel>,
}

impl ScanScreen {
    fn start_scan(&mut self, ctx: &mut Ctx) {
        if matches!(self.load, Load::Scanning) {
            return;
        }
        self.load = Load::Scanning;
        ctx.spawn(|backend| AppEvent::ScanDone(backend.scan()));
    }

    fn finish_scan(&mut self, result: &BackendResult<Vec<ScanEntry>>) {
        match result {
            Ok(entries) => {
                self.entries = entries
                    .iter()
                    .filter(|e| e.item.risk.plannable())
                    .cloned()
                    .map(Entry::new)
                    .collect();
                self.cursor = 0;
                self.offset.set(0);
                self.explain = None;
                self.load = Load::Ready;
            }
            Err(BackendError(detail)) => self.load = Load::Failed(detail.clone()),
        }
    }

    fn matches_filter(&self, e: &Entry) -> bool {
        if self.filter.is_empty() {
            return true;
        }
        let needle = self.filter.to_lowercase();
        e.item.path.to_lowercase().contains(&needle)
            || e.item.rule.as_str().to_lowercase().contains(&needle)
            || e.item.category.code().contains(&needle)
    }

    /// Visible rows: a header per category with items, then its items unless
    /// the group is collapsed.
    fn rows(&self) -> Vec<Row> {
        let mut groups: std::collections::BTreeMap<Category, Vec<usize>> = Default::default();
        for (i, e) in self.entries.iter().enumerate() {
            if self.matches_filter(e) {
                groups.entry(e.item.category).or_default().push(i);
            }
        }
        let mut rows = Vec::new();
        for (cat, idx) in groups {
            rows.push(Row::Group(cat));
            if !self.collapsed.contains(&cat) {
                rows.extend(idx.into_iter().map(Row::Item));
            }
        }
        rows
    }

    /// Indexes of the filtered entries of `cat`, collapsed or not.
    fn group_members(&self, cat: Category) -> Vec<usize> {
        (0..self.entries.len())
            .filter(|&i| {
                self.entries[i].item.category == cat && self.matches_filter(&self.entries[i])
            })
            .collect()
    }

    fn current(&self) -> Option<Row> {
        self.rows().get(self.cursor).copied()
    }

    fn current_group(&self) -> Option<Category> {
        match self.current()? {
            Row::Group(c) => Some(c),
            Row::Item(i) => Some(self.entries[i].item.category),
        }
    }

    fn move_cursor(&mut self, delta: isize) {
        let len = self.rows().len();
        if len == 0 {
            self.cursor = 0;
            return;
        }
        self.cursor = self.cursor.saturating_add_signed(delta).min(len - 1);
    }

    fn clamp_cursor(&mut self) {
        let len = self.rows().len();
        self.cursor = self.cursor.min(len.saturating_sub(1));
    }

    fn toggle_current(&mut self) {
        match self.current() {
            Some(Row::Item(i)) => {
                let e = &mut self.entries[i];
                if e.selectable() {
                    e.selected = !e.selected;
                }
            }
            Some(Row::Group(_)) => self.toggle_group(),
            None => {}
        }
    }

    /// Ticks every selectable item of the group, or clears them when all
    /// are already ticked.
    fn toggle_group(&mut self) {
        let Some(cat) = self.current_group() else {
            return;
        };
        let members: Vec<usize> = self
            .group_members(cat)
            .into_iter()
            .filter(|&i| self.entries[i].selectable())
            .collect();
        let all = members.iter().all(|&i| self.entries[i].selected);
        for i in members {
            self.entries[i].selected = !all;
        }
    }

    fn fold(&mut self, collapse: bool) {
        if let Some(cat) = self.current_group() {
            if collapse {
                self.collapsed.insert(cat);
                // Keep the cursor on the group header.
                if let Some(pos) = self.rows().iter().position(|r| *r == Row::Group(cat)) {
                    self.cursor = pos;
                }
            } else {
                self.collapsed.remove(&cat);
            }
        }
    }

    fn selected_ids(&self) -> Vec<ItemId> {
        self.entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.item.id.clone())
            .collect()
    }

    #[cfg(test)]
    pub fn selected_for_test(&self) -> Vec<Item> {
        self.entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.item.clone())
            .collect()
    }

    fn selected_total(&self) -> (usize, Bytes) {
        let sel: Vec<&Entry> = self.entries.iter().filter(|e| e.selected).collect();
        (sel.len(), sel.iter().map(|e| e.item.bytes).sum())
    }

    fn open_explain(&mut self, ctx: &mut Ctx) {
        let Some(Row::Item(i)) = self.current() else {
            return;
        };
        let path = self.entries[i].item.path.clone();
        let result = ctx.backend.explain(&path).map_err(|e| e.0);
        self.explain = Some(ExplainPanel { path, result });
    }

    fn make_plan(&mut self, ctx: &mut Ctx) -> Action {
        let ids = self.selected_ids();
        if ids.is_empty() {
            ctx.error(text(ctx.lang, "tui.scan.select_first"));
            return Action::None;
        }
        match ctx.backend.plan_selected(&ids) {
            Ok(outcome) if outcome.plan.items.is_empty() => {
                ctx.error(text(ctx.lang, "tui.scan.plan_empty"));
                Action::None
            }
            Ok(outcome) => {
                let code = outcome.plan.plan_hash.confirmation_code();
                *ctx.plan_hash = Some(outcome.plan.plan_hash);
                ctx.info(format(
                    ctx.lang,
                    "tui.scan.plan_created",
                    &[("code", &code)],
                ));
                Action::Goto(Screen::Plan)
            }
            Err(e) => {
                ctx.error(format(
                    ctx.lang,
                    "tui.scan.plan_failed",
                    &[("detail", &e.0)],
                ));
                Action::None
            }
        }
    }

    fn filter_key(&mut self, key: KeyEvent) -> Action {
        match key.code {
            KeyCode::Enter => self.filtering = false,
            KeyCode::Esc => {
                self.filtering = false;
                self.filter.clear();
            }
            KeyCode::Backspace => {
                self.filter.pop();
            }
            KeyCode::Char(c) if !key.modifiers.contains(KeyModifiers::CONTROL) => {
                self.filter.push(c);
            }
            _ => {}
        }
        self.clamp_cursor();
        Action::None
    }

    // ----- rendering -----

    fn render_list(&self, frame: &mut Frame, area: Rect, app: &App) {
        let theme = &app.theme;
        let lang = app.lang;
        let rows = self.rows();
        let height = area.height as usize;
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

        let with_reason = area.width >= REASON_MIN_TOTAL;
        let reason_w = if with_reason { REASON_W + 1 } else { 0 };
        let path_w = (area.width as usize)
            .saturating_sub(CHECK_W + RISK_W + SIZE_W + reason_w + 1)
            .max(8);

        let lines: Vec<Line> = rows
            .iter()
            .enumerate()
            .skip(offset)
            .take(height)
            .map(|(pos, row)| {
                let mut line = match *row {
                    Row::Group(cat) => self.group_line(theme, lang, cat, path_w, with_reason),
                    Row::Item(i) => {
                        self.item_line(theme, lang, app.home.as_deref(), i, path_w, with_reason)
                    }
                };
                if pos == self.cursor {
                    line = line.patch_style(theme.cursor());
                }
                line
            })
            .collect();
        frame.render_widget(Paragraph::new(lines), area);
    }

    fn check_for(&self, members: &[usize]) -> &'static str {
        let sel: Vec<bool> = members
            .iter()
            .filter(|&&i| self.entries[i].selectable())
            .map(|&i| self.entries[i].selected)
            .collect();
        match (sel.iter().filter(|s| **s).count(), sel.len()) {
            (0, _) => "[ ] ",
            (n, total) if n == total => "[x] ",
            _ => "[~] ",
        }
    }

    fn group_line(
        &self,
        theme: &Theme,
        lang: Lang,
        cat: Category,
        path_w: usize,
        with_reason: bool,
    ) -> Line<'static> {
        let members = self.group_members(cat);
        let bytes: Bytes = members.iter().map(|&i| self.entries[i].item.bytes).sum();
        let arrow = if self.collapsed.contains(&cat) {
            '>'
        } else {
            'v'
        };
        let label = format(
            lang,
            "scan.category",
            &[
                ("category", &text(lang, &cat.label_key())),
                ("count", &members.len().to_string()),
            ],
        );
        let mut spans = vec![
            Span::raw(self.check_for(&members)),
            Span::styled(
                widgets::fit(&format!("{arrow} {label}"), path_w),
                theme.bold(),
            ),
            Span::raw(" ".repeat(RISK_W + 1)),
            Span::styled(
                widgets::fit_right(
                    &widgets::size_label(bytes.bytes_reclaimable, bytes.estimate),
                    SIZE_W,
                ),
                theme.bold(),
            ),
        ];
        if with_reason {
            spans.push(Span::raw(" ".repeat(REASON_W + 1)));
        }
        Line::from(spans)
    }

    fn item_line(
        &self,
        theme: &Theme,
        lang: Lang,
        home: Option<&str>,
        idx: usize,
        path_w: usize,
        with_reason: bool,
    ) -> Line<'static> {
        let e = &self.entries[idx];
        let item = &e.item;
        let check = match (e.selectable(), e.selected) {
            (false, _) => "[-] ",
            (true, true) => "[x] ",
            (true, false) => "[ ] ",
        };
        let base = if e.selectable() {
            theme.normal()
        } else {
            theme.dim()
        };
        let name = format!(
            "  {}",
            widgets::shorten_path(&item.path, home, path_w.saturating_sub(2))
        );
        let mut spans = vec![
            Span::styled(check, base),
            Span::styled(widgets::fit(&name, path_w), base),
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
                base,
            ),
        ];
        if with_reason {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(
                widgets::fit(&self.reason_of(lang, e), REASON_W),
                theme.dim(),
            ));
        }
        Line::from(spans)
    }

    /// The short reason shown for an item: why the engine locks it, else
    /// the rule's.
    fn reason_of(&self, lang: Lang, e: &Entry) -> String {
        let item = &e.item;
        if let Some(h) = item.held_by.first() {
            return format(
                lang,
                "tui.scan.held_by",
                &[("name", &h.name), ("pid", &h.pid.to_string())],
            );
        }
        match &e.exclusion {
            Some(Exclusion::ContainsProtected) => text(lang, "tui.scan.contains_protected"),
            Some(why) => text(lang, why.message_key()),
            None => text(lang, &item.reason_key),
        }
    }

    fn header_line(&self, theme: &Theme, lang: Lang, width: u16) -> Line<'static> {
        let with_reason = width >= REASON_MIN_TOTAL;
        let reason_w = if with_reason { REASON_W + 1 } else { 0 };
        let path_w = (width as usize)
            .saturating_sub(CHECK_W + RISK_W + SIZE_W + reason_w + 1)
            .max(8);
        let mut s = format!(
            "{}{} {}{}",
            " ".repeat(CHECK_W),
            widgets::fit(&text(lang, "tui.scan.col.item"), path_w),
            widgets::fit(&text(lang, "tui.scan.col.risk"), RISK_W),
            widgets::fit_right(&text(lang, "tui.scan.col.size"), SIZE_W),
        );
        if with_reason {
            s.push(' ');
            s.push_str(&widgets::fit(&text(lang, "tui.scan.col.reason"), REASON_W));
        }
        Line::styled(
            s,
            theme
                .dim()
                .add_modifier(ratatui::style::Modifier::UNDERLINED),
        )
    }

    fn render_footer(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        let [detail, totals] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).areas(area);

        // Detail: why the item under the cursor is what it is.
        let detail_text = match self.current() {
            Some(Row::Item(i)) => self.reason_of(lang, &self.entries[i]),
            _ => String::new(),
        };
        frame.render_widget(
            Paragraph::new(Line::styled(format!(" {detail_text}"), theme.dim())),
            detail,
        );

        let line = if self.filtering {
            Line::from(vec![
                Span::styled(
                    format(lang, "tui.scan.filter_prompt", &[("text", &self.filter)]),
                    theme.accent(),
                ),
                Span::styled("_", theme.accent()),
            ])
        } else {
            let (count, bytes) = self.selected_total();
            let mut spans = vec![
                Span::styled(
                    format(lang, "tui.scan.selected", &[("count", &count.to_string())]),
                    theme.bold(),
                ),
                Span::raw("  "),
                Span::styled(
                    format(
                        lang,
                        "tui.scan.reclaimable",
                        &[(
                            "size",
                            &widgets::size_label(bytes.bytes_reclaimable, bytes.estimate),
                        )],
                    ),
                    theme.bold(),
                ),
            ];
            if bytes.estimate {
                spans.push(Span::styled(
                    format!("  {}", text(lang, "tui.scan.estimate_legend")),
                    theme.dim(),
                ));
            }
            if !self.filter.is_empty() {
                spans.push(Span::styled(
                    format!(
                        "  {}",
                        format(lang, "tui.scan.filter_active", &[("text", &self.filter)])
                    ),
                    theme.accent(),
                ));
            }
            Line::from(spans)
        };
        frame.render_widget(Paragraph::new(line), totals);
    }

    fn render_explain(&self, frame: &mut Frame, area: Rect, app: &App, panel: &ExplainPanel) {
        let (theme, lang) = (&app.theme, app.lang);
        let mut lines: Vec<Line> = Vec::new();
        match &panel.result {
            Ok(e) => {
                for l in e.view(lang).render(lang).lines() {
                    lines.push(Line::raw(l.to_owned()));
                }
                if let Some(cost) = e.item.as_ref().and_then(|i| i.cost_key.as_deref()) {
                    lines.push(Line::default());
                    lines.push(Line::styled(text(lang, cost), theme.warn()));
                }
            }
            Err(detail) => {
                lines.push(Line::raw(panel.path.clone()));
                lines.push(Line::styled(
                    format(lang, "tui.explain.failed", &[("detail", detail)]),
                    theme.danger(),
                ));
            }
        }
        lines.push(Line::default());
        lines.push(Line::styled(text(lang, "tui.explain.close"), theme.dim()));
        let box_w = area.width.min(76);
        let inner_w = box_w.saturating_sub(2);
        let wrapped_h = widgets::wrapped_height(&lines, inner_w);
        let height = wrapped_h.saturating_add(2).min(area.height);
        let rect = widgets::centered(area, box_w, height);
        let inner = widgets::popup(frame, rect, theme, &text(lang, "tui.explain.title"));
        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    }
}

impl ScreenView for ScanScreen {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App) {
        let (theme, lang) = (&app.theme, app.lang);
        match &self.load {
            Load::Idle | Load::Scanning => {
                let msg = format!(
                    "{} {}",
                    widgets::spinner(app.tick),
                    text(lang, "tui.scan.scanning")
                );
                let r = widgets::centered(area, area.width, 1);
                frame.render_widget(
                    Paragraph::new(Line::styled(msg, theme.accent())).centered(),
                    r,
                );
                return;
            }
            Load::Failed(detail) => {
                let msg = format(lang, "tui.scan.failed", &[("detail", detail)]);
                let r = widgets::centered(area, area.width, 3);
                frame.render_widget(
                    Paragraph::new(Line::styled(msg, theme.danger()))
                        .centered()
                        .wrap(Wrap { trim: true }),
                    r,
                );
                return;
            }
            Load::Ready => {}
        }
        if self.entries.is_empty() {
            let r = widgets::centered(area, area.width, 1);
            frame.render_widget(
                Paragraph::new(Line::styled(text(lang, "tui.scan.empty"), theme.dim())).centered(),
                r,
            );
            return;
        }
        let [header, list, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(2),
        ])
        .areas(area);
        frame.render_widget(
            Paragraph::new(self.header_line(theme, lang, area.width)),
            header,
        );
        if self.rows().is_empty() {
            let r = widgets::centered(list, list.width, 1);
            frame.render_widget(
                Paragraph::new(Line::styled(text(lang, "tui.scan.no_match"), theme.dim()))
                    .centered(),
                r,
            );
        } else {
            self.render_list(frame, list, app);
        }
        self.render_footer(frame, footer, app);
        if let Some(panel) = &self.explain {
            self.render_explain(frame, area, app, panel);
        }
    }

    fn handle_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action {
        if self.filtering {
            return self.filter_key(key);
        }
        if self.explain.is_some() {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('e' | 'q') | KeyCode::Enter
            ) {
                self.explain = None;
            }
            return Action::None;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return Action::Unhandled;
        }
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => self.move_cursor(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_cursor(-1),
            KeyCode::PageDown => self.move_cursor(10),
            KeyCode::PageUp => self.move_cursor(-10),
            KeyCode::Home | KeyCode::Char('g') => self.cursor = 0,
            KeyCode::End | KeyCode::Char('G') => self.cursor = usize::MAX,
            KeyCode::Char(' ') => self.toggle_current(),
            KeyCode::Char('a') => self.toggle_group(),
            KeyCode::Enter => match self.current() {
                Some(Row::Group(c)) => self.fold(!self.collapsed.contains(&c)),
                Some(Row::Item(_)) => self.open_explain(ctx),
                None => {}
            },
            KeyCode::Left | KeyCode::Char('h') => self.fold(true),
            KeyCode::Right | KeyCode::Char('l') => self.fold(false),
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('e') => self.open_explain(ctx),
            KeyCode::Char('r') => self.start_scan(ctx),
            KeyCode::Char('p') => return self.make_plan(ctx),
            KeyCode::Esc if !self.filter.is_empty() => self.filter.clear(),
            _ => return Action::Unhandled,
        }
        self.clamp_cursor();
        Action::None
    }

    fn on_event(&mut self, event: &AppEvent, _ctx: &mut Ctx) {
        let AppEvent::ScanDone(result) = event else {
            return;
        };
        self.finish_scan(result);
    }

    fn on_start(&mut self, ctx: &mut Ctx) {
        self.start_scan(ctx);
    }

    fn hints(&self) -> Vec<Hint> {
        if self.filtering {
            return vec![("Enter", "tui.hint.apply"), ("Esc", "tui.hint.clear")];
        }
        if self.explain.is_some() {
            return vec![("Esc", "tui.hint.close")];
        }
        vec![
            ("Space", "tui.hint.toggle"),
            ("a", "tui.hint.group"),
            ("/", "tui.hint.filter"),
            ("e", "tui.hint.explain"),
            ("r", "tui.hint.rescan"),
            ("p", "tui.hint.plan"),
        ]
    }
}
