//! Application state: the active screen, shared data, the tab bar, the help
//! overlay and key routing.
//!
//! Adding a screen: create `screens/<name>.rs` with a type implementing
//! [`ScreenView`], add it as a field of `Screens` and one arm each to
//! `Screens::get`/`get_mut`, and give the [`Screen`] enum its variant.

use std::sync::Arc;
use std::sync::mpsc::Sender;
use std::thread;

use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::{Lang, PlanHash};
use kitx9_sweep_engine::usecases::apply::ApplyOutcome;
use kitx9_sweep_engine::usecases::purge::PurgeReport;
use kitx9_sweep_engine::usecases::runs::RunSummary;
use kitx9_sweep_engine::usecases::undo::UndoReport;
use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::backend::{BackendResult, ScanEntry, TuiBackend};
use super::screens::Screens;
use super::theme::Theme;
use super::widgets::{self, Hint};

/// The four screens, in tab order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Screen {
    Scan,
    Plan,
    Approve,
    Runs,
}

impl Screen {
    pub const ALL: [Screen; 4] = [Screen::Scan, Screen::Plan, Screen::Approve, Screen::Runs];

    pub fn index(self) -> usize {
        Screen::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    /// The tab label's message key.
    pub const fn label_key(self) -> &'static str {
        match self {
            Screen::Scan => "tui.tab.scan",
            Screen::Plan => "tui.tab.plan",
            Screen::Approve => "tui.tab.approve",
            Screen::Runs => "tui.tab.runs",
        }
    }

    pub fn next(self) -> Screen {
        Screen::ALL[(self.index() + 1) % Screen::ALL.len()]
    }

    pub fn prev(self) -> Screen {
        Screen::ALL[(self.index() + Screen::ALL.len() - 1) % Screen::ALL.len()]
    }
}

/// What a screen asks the app to do after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The screen used the key.
    None,
    /// The screen did not use the key; global keys (quit, tabs, help) apply.
    Unhandled,
    Quit,
    Goto(Screen),
}

/// Results of background work, delivered through the app's channel.
#[derive(Debug)]
pub enum AppEvent {
    ScanDone(BackendResult<Vec<ScanEntry>>),
    /// An apply started from the Approve screen finished.
    ApplyDone(PlanHash, BackendResult<ApplyOutcome>),
    RunsLoaded(BackendResult<Vec<RunSummary>>),
    UndoDone(BackendResult<UndoReport>),
    PurgeDone(BackendResult<PurgeReport>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// A one-line message shown in the status bar until the next key press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub kind: NoticeKind,
    pub text: String,
}

/// What a screen may use while handling a key or an event.
pub struct Ctx<'a> {
    pub lang: Lang,
    pub backend: &'a Arc<dyn TuiBackend>,
    pub tx: &'a Sender<AppEvent>,
    pub plan_hash: &'a mut Option<PlanHash>,
    pub notice: &'a mut Option<Notice>,
    pub home: Option<&'a str>,
}

impl Ctx<'_> {
    pub fn info(&mut self, text: String) {
        *self.notice = Some(Notice {
            kind: NoticeKind::Info,
            text,
        });
    }

    pub fn error(&mut self, text: String) {
        *self.notice = Some(Notice {
            kind: NoticeKind::Error,
            text,
        });
    }

    /// Runs `work` on a background thread and sends its event to the app.
    /// The UI keeps drawing meanwhile.
    pub fn spawn(&self, work: impl FnOnce(&dyn TuiBackend) -> AppEvent + Send + 'static) {
        let backend = Arc::clone(self.backend);
        let tx = self.tx.clone();
        thread::spawn(move || {
            // The receiver is gone when the UI has quit; nothing to report to.
            let _ = tx.send(work(backend.as_ref()));
        });
    }
}

/// One screen. `render` only reads; state changes happen in `handle_key`
/// and `on_event`.
pub trait ScreenView {
    fn render(&self, frame: &mut Frame, area: Rect, app: &App);

    fn handle_key(&mut self, key: KeyEvent, ctx: &mut Ctx) -> Action;

    /// Background work finished. Screens ignore events that are not theirs.
    fn on_event(&mut self, _event: &AppEvent, _ctx: &mut Ctx) {}

    /// The screen became the active one (tab switch or `Action::Goto`).
    fn on_enter(&mut self, _ctx: &mut Ctx) {}

    /// Called once when the app starts, to begin loading.
    fn on_start(&mut self, _ctx: &mut Ctx) {}

    /// Key hints for the status bar.
    fn hints(&self) -> Vec<Hint> {
        Vec::new()
    }

    /// Screen-specific key entries for the `?` help overlay. When empty, the
    /// default global + Scan help table is shown.
    fn help_keys(&self) -> Vec<Hint> {
        Vec::new()
    }
}

#[derive(Debug)]
pub struct App {
    pub active: Screen,
    pub lang: Lang,
    pub theme: Theme,
    pub backend: Arc<dyn TuiBackend>,
    pub tx: Sender<AppEvent>,
    /// The latest plan made in this session; the Plan screen shows it.
    pub plan_hash: Option<PlanHash>,
    pub notice: Option<Notice>,
    pub help_open: bool,
    pub should_quit: bool,
    /// Counts redraw ticks; drives the spinner.
    pub tick: u64,
    pub home: Option<String>,
    pub screens: Screens,
}

impl App {
    pub fn new(
        backend: Arc<dyn TuiBackend>,
        lang: Lang,
        theme: Theme,
        tx: Sender<AppEvent>,
    ) -> Self {
        let home = backend.home();
        Self {
            active: Screen::Scan,
            lang,
            theme,
            backend,
            tx,
            plan_hash: None,
            notice: None,
            help_open: false,
            should_quit: false,
            tick: 0,
            home,
            screens: Screens::default(),
        }
    }

    /// Splits the app into the screens and the context they may use.
    fn with_ctx<R>(&mut self, f: impl FnOnce(&mut Screens, &mut Ctx, Screen) -> R) -> R {
        let mut ctx = Ctx {
            lang: self.lang,
            backend: &self.backend,
            tx: &self.tx,
            plan_hash: &mut self.plan_hash,
            notice: &mut self.notice,
            home: self.home.as_deref(),
        };
        f(&mut self.screens, &mut ctx, self.active)
    }

    /// Starts loading the first screen. Call once before the event loop.
    pub fn start(&mut self) {
        self.with_ctx(|screens, ctx, _| {
            for s in Screen::ALL {
                screens.get_mut(s).on_start(ctx);
            }
        });
    }

    pub fn tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
    }

    pub fn handle_event(&mut self, event: AppEvent) {
        self.with_ctx(|screens, ctx, _| {
            for s in Screen::ALL {
                screens.get_mut(s).on_event(&event, ctx);
            }
        });
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        self.notice = None;
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }
        if self.help_open {
            if matches!(
                key.code,
                KeyCode::Esc | KeyCode::Char('?' | 'q') | KeyCode::Enter
            ) {
                self.help_open = false;
            }
            return;
        }
        let before = self.active;
        let action =
            self.with_ctx(|screens, ctx, active| screens.get_mut(active).handle_key(key, ctx));
        self.apply(action, key);
        if self.active != before {
            self.with_ctx(|screens, ctx, active| screens.get_mut(active).on_enter(ctx));
        }
    }

    fn apply(&mut self, action: Action, key: KeyEvent) {
        match action {
            Action::None => {}
            Action::Quit => self.should_quit = true,
            Action::Goto(screen) => self.active = screen,
            Action::Unhandled => match key.code {
                KeyCode::Char('q') | KeyCode::Esc => self.should_quit = true,
                KeyCode::Char('?') => self.help_open = true,
                KeyCode::Tab => self.active = self.active.next(),
                KeyCode::BackTab => self.active = self.active.prev(),
                KeyCode::Char(c @ '1'..='4') => {
                    self.active = Screen::ALL[c as usize - '1' as usize];
                }
                _ => {}
            },
        }
    }

    pub fn render(&self, frame: &mut Frame) {
        let area = frame.area();
        let [tabs, body, status] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(area);
        frame.render_widget(Paragraph::new(self.tab_bar()), tabs);
        let screen = self.screens.get(self.active);
        screen.render(frame, body, self);
        frame.render_widget(Paragraph::new(self.status_line(screen.hints())), status);
        if self.help_open {
            self.render_help(frame, area);
        }
    }

    fn tab_bar(&self) -> Line<'static> {
        let mut spans = vec![Span::styled(" kitx9-sweep ", self.theme.bold())];
        for s in Screen::ALL {
            let label = format!(" {} {} ", s.index() + 1, text(self.lang, s.label_key()));
            let style = if s == self.active {
                self.theme.cursor()
            } else {
                self.theme.dim()
            };
            spans.push(Span::styled(label, style));
        }
        Line::from(spans)
    }

    fn status_line(&self, hints: Vec<Hint>) -> Line<'static> {
        if let Some(n) = &self.notice {
            let style = match n.kind {
                NoticeKind::Info => self.theme.ok(),
                NoticeKind::Error => self.theme.danger(),
            };
            return Line::styled(format!(" {}", n.text), style);
        }
        let mut hints = hints;
        hints.push(("?", "tui.hint.help"));
        hints.push(("q", "tui.hint.quit"));
        widgets::footer_hints(&self.theme, self.lang, &hints)
    }

    fn render_help(&self, frame: &mut Frame, area: Rect) {
        const DEFAULT_KEYS: &[(&str, &str)] = &[
            ("1-4 / Tab", "tui.help.screens"),
            ("Up Down j k", "tui.help.move"),
            ("Space", "tui.help.toggle"),
            ("a", "tui.help.toggle_group"),
            ("Enter", "tui.help.fold"),
            ("/", "tui.help.filter"),
            ("e", "tui.help.explain"),
            ("r", "tui.help.rescan"),
            ("p", "tui.help.plan"),
            ("u", "tui.runs.help_undo"),
            ("P", "tui.runs.help_purge"),
            ("?", "tui.help.help"),
            ("q / Esc", "tui.help.quit"),
        ];
        let screen_keys = self.screens.get(self.active).help_keys();
        let keys: Vec<(&str, &str)> = if screen_keys.is_empty() {
            DEFAULT_KEYS.to_vec()
        } else {
            let mut out = vec![("1-4 / Tab", "tui.help.screens")];
            out.extend(screen_keys);
            out.push(("?", "tui.help.help"));
            out.push(("q / Esc", "tui.help.quit"));
            out
        };
        let key_w = keys
            .iter()
            .map(|(k, _)| k.chars().count() + 2)
            .max()
            .unwrap_or(14)
            .max(14);
        let rect = widgets::centered(area, 64, keys.len() as u16 + 4);
        let inner = widgets::popup(frame, rect, &self.theme, &text(self.lang, "tui.help.title"));
        let mut lines: Vec<Line> = keys
            .iter()
            .map(|(k, d)| {
                Line::from(vec![
                    Span::styled(widgets::fit(k, key_w), self.theme.accent()),
                    Span::raw(text(self.lang, d)),
                ])
            })
            .collect();
        lines.push(Line::default());
        lines.push(Line::styled(
            text(self.lang, "tui.help.close"),
            self.theme.dim(),
        ));
        frame.render_widget(Paragraph::new(lines), inner);
    }
}
