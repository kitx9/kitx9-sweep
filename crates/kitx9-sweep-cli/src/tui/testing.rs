//! Test support: a fake backend over the engine's in-memory world, sample
//! scan items, and snapshot helpers built on ratatui's `TestBackend`.

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use kitx9_sweep_core::{
    Approval, Bytes, Category, HeldBy, Item, ItemId, Lang, PlanHash, Risk, RuleId, RunId,
    ScanRecord, Timestamp,
};
use kitx9_sweep_engine::Config;
use kitx9_sweep_engine::ports::{Approver, Clock, StateStore};
use kitx9_sweep_engine::testing::FakeWorld;
use kitx9_sweep_engine::usecases::apply::ApplyOutcome;
use kitx9_sweep_engine::usecases::attempts::{ApprovalAttempts, AttemptStatus};
use kitx9_sweep_engine::usecases::plan::{Explanation, PlanOutcome, PlanSummary, StoredPlan};
use kitx9_sweep_engine::usecases::purge::{PurgeReport, PurgeRequest};
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary};
use kitx9_sweep_engine::usecases::undo::UndoReport;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;

use super::app::{App, AppEvent};
use super::backend::{BackendResult, ScanEntry, TuiBackend, scan_entries};
use super::theme::Theme;

/// What the screens asked the backend to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Scan,
    Plan(Vec<ItemId>),
    Explain(String),
    Runs,
    RunDetail(RunId),
    Undo(RunId),
    Purge(PurgeRequest),
    ListPlans,
    StoredPlan(PlanHash),
}

/// A backend over `FakeWorld`: scan returns canned items (and stores them as
/// the latest scan, as the real engine does); everything else is the real
/// engine on in-memory fakes. Calls are recorded.
#[derive(Debug)]
pub struct FakeBackend {
    pub world: FakeWorld,
    items: Mutex<Vec<Item>>,
    calls: Mutex<Vec<Call>>,
    config: Mutex<Config>,
    attempts: ApprovalAttempts,
}

impl FakeBackend {
    pub fn new(items: Vec<Item>) -> Self {
        Self {
            world: FakeWorld::new(),
            items: Mutex::new(items),
            calls: Mutex::new(Vec::new()),
            config: Mutex::new(Config::default()),
            attempts: ApprovalAttempts::default(),
        }
    }

    pub fn set_config(&self, config: Config) {
        *self.config.lock().unwrap() = config;
    }

    pub fn calls(&self) -> Vec<Call> {
        self.calls.lock().unwrap().clone()
    }

    fn record(&self, call: Call) {
        self.calls.lock().unwrap().push(call);
    }
}

impl TuiBackend for FakeBackend {
    fn home(&self) -> Option<String> {
        Some("/home/u".into())
    }

    fn scan(&self) -> BackendResult<Vec<ScanEntry>> {
        self.record(Call::Scan);
        let items = self.items.lock().unwrap().clone();
        let record = ScanRecord::new(self.world.clock.now(), items.clone());
        self.world.state.save_scan(&record).unwrap();
        scan_entries(&self.world.engine, items)
    }

    fn plan_selected(&self, ids: &[ItemId]) -> BackendResult<PlanOutcome> {
        self.record(Call::Plan(ids.to_vec()));
        Ok(self.world.engine.plan_selected(ids)?)
    }

    fn explain(&self, target: &str) -> BackendResult<Explanation> {
        self.record(Call::Explain(target.to_owned()));
        Ok(self.world.engine.explain(target)?)
    }

    fn approve(&self, hash: &PlanHash, approver: &dyn Approver) -> BackendResult<Approval> {
        Ok(self
            .world
            .engine
            .approve_with_attempts(&self.attempts, hash.as_str(), approver)?)
    }

    fn approval_attempts(&self, hash: &PlanHash) -> AttemptStatus {
        self.attempts.status(hash.as_str())
    }

    fn apply(&self, hash: &PlanHash) -> BackendResult<ApplyOutcome> {
        Ok(self.world.engine.apply_or_pending(hash)?)
    }

    fn runs(&self) -> BackendResult<Vec<RunSummary>> {
        self.record(Call::Runs);
        Ok(self.world.engine.list_runs()?)
    }

    fn run_detail(&self, run_id: &RunId) -> BackendResult<RunDetail> {
        self.record(Call::RunDetail(run_id.clone()));
        Ok(self.world.engine.show_run(run_id)?)
    }

    fn undo(&self, run_id: &RunId) -> BackendResult<UndoReport> {
        self.record(Call::Undo(run_id.clone()));
        Ok(self.world.engine.undo(run_id)?)
    }

    fn purge(&self, request: &PurgeRequest) -> BackendResult<PurgeReport> {
        self.record(Call::Purge(request.clone()));
        Ok(self.world.engine.purge(request)?)
    }

    fn config(&self) -> Config {
        self.config.lock().unwrap().clone()
    }

    fn list_plans(&self) -> BackendResult<Vec<PlanSummary>> {
        self.record(Call::ListPlans);
        Ok(self.world.engine.list_plans()?)
    }

    fn stored_plan(&self, hash: &PlanHash) -> BackendResult<StoredPlan> {
        self.record(Call::StoredPlan(hash.clone()));
        Ok(self.world.engine.stored_plan(hash)?)
    }

    fn now(&self) -> Timestamp {
        self.world.clock.now()
    }

    fn tz_offset_secs(&self, _ts: Timestamp) -> i64 {
        0
    }
}

const MIB: u64 = 1024 * 1024;

pub fn item(path: &str, category: Category, rule: &str, risk: Risk, size_mib: u64) -> Item {
    Item {
        id: ItemId::from_path(path),
        path: path.to_owned(),
        category,
        risk,
        rule: RuleId::new(rule).unwrap(),
        bytes: Bytes {
            bytes_logical: size_mib * MIB,
            bytes_reclaimable: size_mib * MIB,
            estimate: false,
        },
        reason_key: format!("rule.{rule}.reason"),
        cost_key: None,
        held_by: vec![],
        contains_protected: false,
        last_used_ms: None,
        identity: None,
        selected: risk.auto_selectable(),
    }
}

/// Two Node items, one Rust item, a `user_data` download, an item held by a
/// running process and a `protected` item that must never show.
pub fn sample_items() -> Vec<Item> {
    let mut estimate = item(
        "/home/u/.local/share/pnpm/store",
        Category::Node,
        "node.pnpm-store",
        Risk::Redownload,
        3072,
    );
    estimate.bytes.estimate = true;
    let mut held = item(
        "/home/u/.cache/mozilla/firefox",
        Category::Browser,
        "browser.firefox-cache",
        Risk::Regenerable,
        512,
    );
    held.held_by = vec![HeldBy {
        pid: 4242,
        name: "firefox".into(),
    }];
    held.selected = false;
    vec![
        item(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Redownload,
            1536,
        ),
        estimate,
        item(
            "/home/u/.cargo/registry",
            Category::Rust,
            "rust.cargo-registry",
            Risk::Redownload,
            800,
        ),
        item(
            "/home/u/Downloads/old.iso",
            Category::Downloads,
            "node.npm-cache",
            Risk::UserData,
            4096,
        ),
        held,
        item(
            "/home/u/.ssh",
            Category::Other,
            "node.npm-cache",
            Risk::Protected,
            1,
        ),
    ]
}

pub struct Harness {
    pub app: App,
    pub rx: Receiver<AppEvent>,
    pub backend: Arc<FakeBackend>,
}

impl Harness {
    /// An app on `items`, started, with the scan finished.
    pub fn new(items: Vec<Item>) -> Self {
        Self::with_theme(items, Theme::colored())
    }

    pub fn with_theme(items: Vec<Item>, theme: Theme) -> Self {
        let backend = Arc::new(FakeBackend::new(items));
        let (tx, rx) = mpsc::channel();
        let mut app = App::new(backend.clone(), Lang::En, theme, tx);
        app.start();
        let mut h = Self { app, rx, backend };
        h.wait_event();
        h
    }

    /// Waits for one background event and delivers it.
    pub fn wait_event(&mut self) {
        let ev = self
            .rx
            .recv_timeout(Duration::from_secs(10))
            .expect("background event");
        self.app.handle_event(ev);
    }

    pub fn press(&mut self, code: KeyCode) {
        self.app.handle_key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    pub fn type_str(&mut self, s: &str) {
        for c in s.chars() {
            self.press(KeyCode::Char(c));
        }
    }

    pub fn draw(&self, width: u16, height: u16) -> Buffer {
        let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        terminal.draw(|f| self.app.render(f)).unwrap();
        terminal.backend().buffer().clone()
    }

    pub fn screen(&self, width: u16, height: u16) -> String {
        buffer_text(&self.draw(width, height))
    }
}

/// The buffer as plain text, trailing spaces trimmed.
pub fn buffer_text(buf: &Buffer) -> String {
    let mut out = String::new();
    for y in 0..buf.area.height {
        let mut line = String::new();
        for x in 0..buf.area.width {
            line.push_str(buf[(x, y)].symbol());
        }
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

/// Masks the random suffix of run ids (`run-<ms>-<8 hex>`) with `x`, so
/// snapshots stay stable. The width is kept, so the layout is unchanged.
fn mask_run_ids(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("run-") {
        out.push_str(&rest[..at + 4]);
        rest = &rest[at + 4..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let suffix = rest.get(digits + 1..digits + 9);
        let is_id = digits > 0
            && rest[digits..].starts_with('-')
            && suffix.is_some_and(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
        if is_id {
            out.push_str(&rest[..=digits]);
            out.push_str("xxxxxxxx");
            rest = &rest[digits + 9..];
        }
    }
    out.push_str(rest);
    out
}

/// Compares `actual` with `snapshots/<name>.txt`. Run with
/// `UPDATE_SNAPSHOTS=1` to write the file. Run id suffixes are masked.
pub fn assert_snapshot(name: &str, actual: &str) {
    let masked = mask_run_ids(actual);
    let actual = masked.as_str();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("src/tui/snapshots")
        .join(format!("{name}.txt"));
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path).unwrap_or_else(|_| {
        panic!(
            "missing snapshot {}; run with UPDATE_SNAPSHOTS=1",
            path.display()
        )
    });
    assert_eq!(
        actual, expected,
        "snapshot `{name}` differs; rerun with UPDATE_SNAPSHOTS=1 to accept"
    );
}
