//! Engine access for the TUI.
//!
//! Screens never touch the engine directly: they go through [`TuiBackend`],
//! so tests can run them against fakes and so the TUI holds no cleaning
//! logic of its own. Methods block; the UI calls the slow ones (scan) from a
//! background thread through `Ctx::spawn`.

use std::fmt;

use kitx9_sweep_core::{Approval, Item, ItemId, PlanHash, RunId, Timestamp};
use kitx9_sweep_engine::ports::Approver;
use kitx9_sweep_engine::usecases::apply::ApplyOutcome;
use kitx9_sweep_engine::usecases::attempts::{ApprovalAttempts, AttemptStatus};
use kitx9_sweep_engine::usecases::plan::{
    Exclusion, Explanation, PlanOutcome, PlanSummary, StoredPlan,
};
use kitx9_sweep_engine::usecases::purge::{PurgeReport, PurgeRequest};
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary};
use kitx9_sweep_engine::usecases::scan::ScanRequest;
use kitx9_sweep_engine::usecases::undo::UndoReport;
use kitx9_sweep_engine::{Config, Engine, EngineError};
use kitx9_sweep_rules::Var;

/// A failed engine call, reduced to text for the status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackendError(pub String);

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<EngineError> for BackendError {
    fn from(e: EngineError) -> Self {
        Self(e.to_string())
    }
}

pub type BackendResult<T> = Result<T, BackendError>;

/// One scanned item and the engine's answer to whether a human may select
/// it: `None` when a selection of it would be planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScanEntry {
    pub item: Item,
    pub exclusion: Option<Exclusion>,
}

/// Everything the screens need from the engine.
pub trait TuiBackend: Send + Sync + fmt::Debug {
    /// The user's home directory, used to shorten paths to `~`.
    fn home(&self) -> Option<String>;
    /// Scans (global scope), stores the result as the latest scan, and says
    /// which items a selection could not plan.
    fn scan(&self) -> BackendResult<Vec<ScanEntry>>;
    /// Builds and stores a plan from exactly the latest-scan items `ids`,
    /// or refuses naming the ids it will not plan.
    fn plan_selected(&self, ids: &[ItemId]) -> BackendResult<PlanOutcome>;
    fn explain(&self, target: &str) -> BackendResult<Explanation>;
    /// Records an approval under the engine's wrong-code limit. Only human
    /// UIs call this, with their own approver.
    fn approve(&self, hash: &PlanHash, approver: &dyn Approver) -> BackendResult<Approval>;
    /// Wrong codes left for `hash` before it is locked.
    fn approval_attempts(&self, hash: &PlanHash) -> AttemptStatus;
    /// Applies, or reports the `pending@1` document while unapproved.
    fn apply(&self, hash: &PlanHash) -> BackendResult<ApplyOutcome>;
    fn runs(&self) -> BackendResult<Vec<RunSummary>>;
    fn run_detail(&self, run_id: &RunId) -> BackendResult<RunDetail>;
    fn undo(&self, run_id: &RunId) -> BackendResult<UndoReport>;
    fn purge(&self, request: &PurgeRequest) -> BackendResult<PurgeReport>;
    /// The user's settings from `config.toml` (purge retention).
    fn config(&self) -> Config;
    /// Saved plans with their engine status, newest first.
    fn list_plans(&self) -> BackendResult<Vec<PlanSummary>>;
    /// One saved plan with its engine status.
    fn stored_plan(&self, hash: &PlanHash) -> BackendResult<StoredPlan>;
    /// Current wall-clock timestamp from the engine's clock.
    fn now(&self) -> Timestamp;
    /// Local timezone offset from UTC in seconds at `ts`.
    fn tz_offset_secs(&self, ts: Timestamp) -> i64;
}

/// Scans through the engine and pairs each item with its exclusion.
pub fn scan_entries(engine: &Engine, items: Vec<Item>) -> BackendResult<Vec<ScanEntry>> {
    let exclusions = engine.selection_exclusions(&items)?;
    Ok(items
        .into_iter()
        .zip(exclusions)
        .map(|(item, exclusion)| ScanEntry { item, exclusion })
        .collect())
}

/// The real backend: the engine built by the platform crate.
#[derive(Debug, Clone)]
pub struct EngineBackend {
    engine: Engine,
    config: Config,
    /// Wrong confirmation codes, until the TUI exits.
    attempts: ApprovalAttempts,
}

impl EngineBackend {
    /// `config` comes from `kitx9_sweep_platform::load_config`, the same
    /// reader the CLI and the desktop app use.
    pub fn new(engine: Engine, config: Config) -> Self {
        Self {
            engine,
            config,
            attempts: ApprovalAttempts::default(),
        }
    }
}

impl TuiBackend for EngineBackend {
    fn home(&self) -> Option<String> {
        self.engine
            .vars()
            .get(Var::Home)
            .map(|p| p.display().to_string())
    }

    fn scan(&self) -> BackendResult<Vec<ScanEntry>> {
        let items = self.engine.scan_and_save(&ScanRequest::default())?;
        scan_entries(&self.engine, items)
    }

    fn plan_selected(&self, ids: &[ItemId]) -> BackendResult<PlanOutcome> {
        Ok(self.engine.plan_selected(ids)?)
    }

    fn explain(&self, target: &str) -> BackendResult<Explanation> {
        Ok(self.engine.explain(target)?)
    }

    fn approve(&self, hash: &PlanHash, approver: &dyn Approver) -> BackendResult<Approval> {
        Ok(self
            .engine
            .approve_with_attempts(&self.attempts, hash.as_str(), approver)?)
    }

    fn approval_attempts(&self, hash: &PlanHash) -> AttemptStatus {
        self.attempts.status(hash.as_str())
    }

    fn apply(&self, hash: &PlanHash) -> BackendResult<ApplyOutcome> {
        Ok(self.engine.apply_or_pending(hash)?)
    }

    fn runs(&self) -> BackendResult<Vec<RunSummary>> {
        Ok(self.engine.list_runs()?)
    }

    fn run_detail(&self, run_id: &RunId) -> BackendResult<RunDetail> {
        Ok(self.engine.show_run(run_id)?)
    }

    fn undo(&self, run_id: &RunId) -> BackendResult<UndoReport> {
        Ok(self.engine.undo(run_id)?)
    }

    fn purge(&self, request: &PurgeRequest) -> BackendResult<PurgeReport> {
        Ok(self.engine.purge(request)?)
    }

    fn config(&self) -> Config {
        self.config.clone()
    }

    fn list_plans(&self) -> BackendResult<Vec<PlanSummary>> {
        Ok(self.engine.list_plans()?)
    }

    fn stored_plan(&self, hash: &PlanHash) -> BackendResult<StoredPlan> {
        Ok(self.engine.stored_plan(hash)?)
    }

    fn now(&self) -> Timestamp {
        self.engine.now()
    }

    fn tz_offset_secs(&self, ts: Timestamp) -> i64 {
        kitx9_sweep_platform::local_utc_offset_secs(ts)
    }
}
