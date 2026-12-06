//! Engine access for the TUI.
//!
//! Screens never touch the engine directly: they go through [`TuiBackend`],
//! so tests can run them against fakes and so the TUI holds no cleaning
//! logic of its own. Methods block; the UI calls the slow ones (scan) from a
//! background thread through `Ctx::spawn`.

use std::fmt;

use kitx9_sweep_core::{ApplyReport, Approval, Item, Plan, PlanHash, Risk, RunId, Timestamp};
use kitx9_sweep_engine::ports::Approver;
use kitx9_sweep_engine::usecases::plan::{Explanation, PlanOutcome, PlanRequest, PlanSummary};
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

/// Everything the screens need from the engine.
pub trait TuiBackend: Send + Sync + fmt::Debug {
    /// The user's home directory, used to shorten paths to `~`.
    fn home(&self) -> Option<String>;
    /// Scans (global scope) and stores the result as the latest scan.
    fn scan(&self) -> BackendResult<Vec<Item>>;
    /// Builds and stores a plan from exactly `items`.
    fn plan(&self, items: &[Item]) -> BackendResult<PlanOutcome>;
    fn explain(&self, target: &str) -> BackendResult<Explanation>;
    /// Records an approval. Only human UIs call this, with their own approver.
    fn approve(&self, hash: &PlanHash, approver: &dyn Approver) -> BackendResult<Approval>;
    fn apply(&self, hash: &PlanHash) -> BackendResult<ApplyReport>;
    fn runs(&self) -> BackendResult<Vec<RunSummary>>;
    fn run_detail(&self, run_id: &RunId) -> BackendResult<RunDetail>;
    fn undo(&self, run_id: &RunId) -> BackendResult<UndoReport>;
    fn purge(&self, request: &PurgeRequest) -> BackendResult<PurgeReport>;
    /// The user's settings from `config.toml` (purge retention).
    fn config(&self) -> Config;
    /// One stored plan with its approval state, as of now.
    fn plan_view(&self, hash: &PlanHash) -> BackendResult<PlanView>;
    /// Every stored plan with its approval state, newest first.
    fn plan_views(&self) -> BackendResult<Vec<PlanView>>;
    /// Lists saved plans in the state store, newest first.
    fn list_plans(&self) -> BackendResult<Vec<PlanSummary>>;
    /// Loads a saved plan by hash.
    fn load_plan(&self, hash: &PlanHash) -> BackendResult<Plan>;
    /// Current wall-clock timestamp from the engine's clock.
    fn now(&self) -> Timestamp;
    /// Local timezone offset from UTC in seconds at `ts`.
    fn tz_offset_secs(&self, ts: Timestamp) -> i64;
}

/// Where a stored plan stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanStatus {
    /// Waiting for a human.
    Pending,
    /// A valid approval covers it; it can be applied.
    Approved(Approval),
    Expired,
    /// A run for this plan exists; carries the latest run id.
    Applied(RunId),
}

/// A stored plan, its approval and whether it has run, read at `now`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanView {
    pub plan: Plan,
    pub now: Timestamp,
    pub status: PlanStatus,
}

/// Reads one plan's state through the engine's ports.
pub fn plan_view_of(engine: &Engine, hash: &PlanHash) -> BackendResult<PlanView> {
    let state = &engine.ports().state;
    let plan = state
        .load_plan(hash)
        .map_err(|e| BackendError(e.to_string()))?;
    let now = engine.ports().clock.now();
    // The engine's rule for "this plan's approval is used up".
    let applied = engine.applied_run(&plan.plan_hash)?;
    let approval = state
        .load_approval(hash)
        .map_err(|e| BackendError(e.to_string()))?;
    let status = if let Some(run_id) = applied {
        PlanStatus::Applied(run_id)
    } else if plan.is_expired(now) {
        PlanStatus::Expired
    } else {
        match approval {
            Some(a) if a.covers(&plan.plan_hash, now) => PlanStatus::Approved(a),
            _ => PlanStatus::Pending,
        }
    };
    Ok(PlanView { plan, now, status })
}

/// Every stored plan that can be read, newest first.
pub fn plan_views_of(engine: &Engine) -> BackendResult<Vec<PlanView>> {
    let hashes = engine
        .ports()
        .state
        .list_plans()
        .map_err(|e| BackendError(e.to_string()))?;
    let mut views: Vec<PlanView> = hashes
        .iter()
        .filter_map(|h| plan_view_of(engine, h).ok())
        .collect();
    views.sort_by_key(|v| std::cmp::Reverse(v.plan.created_at));
    Ok(views)
}

/// The plan request that covers exactly the risks present in `items`:
/// `user_data` is planned only when the user picked such an item by hand.
pub fn plan_request_for(items: &[Item]) -> PlanRequest {
    let mut risks = vec![Risk::Regenerable, Risk::Redownload];
    if items.iter().any(|i| i.risk == Risk::UserData) {
        risks.push(Risk::UserData);
    }
    PlanRequest {
        risks,
        ..PlanRequest::default()
    }
}

/// The real backend: the engine built by the platform crate.
#[derive(Debug, Clone)]
pub struct EngineBackend {
    engine: Engine,
    config: Config,
}

impl EngineBackend {
    /// `config` comes from `kitx9_sweep_platform::load_config`, the same
    /// reader the CLI and the desktop app use.
    pub fn new(engine: Engine, config: Config) -> Self {
        Self { engine, config }
    }
}

impl TuiBackend for EngineBackend {
    fn home(&self) -> Option<String> {
        self.engine
            .vars()
            .get(Var::Home)
            .map(|p| p.display().to_string())
    }

    fn scan(&self) -> BackendResult<Vec<Item>> {
        Ok(self.engine.scan_and_save(&ScanRequest::default())?)
    }

    fn plan(&self, items: &[Item]) -> BackendResult<PlanOutcome> {
        Ok(self.engine.plan_from(items, &plan_request_for(items))?)
    }

    fn explain(&self, target: &str) -> BackendResult<Explanation> {
        Ok(self.engine.explain(target)?)
    }

    fn approve(&self, hash: &PlanHash, approver: &dyn Approver) -> BackendResult<Approval> {
        Ok(self.engine.approve(hash, approver)?)
    }

    fn apply(&self, hash: &PlanHash) -> BackendResult<ApplyReport> {
        Ok(self.engine.apply(hash)?)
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

    fn plan_view(&self, hash: &PlanHash) -> BackendResult<PlanView> {
        plan_view_of(&self.engine, hash)
    }

    fn plan_views(&self) -> BackendResult<Vec<PlanView>> {
        plan_views_of(&self.engine)
    }

    fn list_plans(&self) -> BackendResult<Vec<PlanSummary>> {
        Ok(self.engine.list_plans()?)
    }

    fn load_plan(&self, hash: &PlanHash) -> BackendResult<Plan> {
        Ok(self.engine.load_plan(hash)?)
    }

    fn now(&self) -> Timestamp {
        self.engine.ports().clock.now()
    }

    fn tz_offset_secs(&self, ts: Timestamp) -> i64 {
        kitx9_sweep_platform::local_utc_offset_secs(ts)
    }
}
