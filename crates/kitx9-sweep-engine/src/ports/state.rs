use std::path::PathBuf;

use kitx9_sweep_core::{Approval, Plan, PlanHash, Policy, Run, RunId, ScanRecord, UserSettings};

use super::PortResult;

/// A held per-plan lock. The lock is released when this value is dropped, and
/// by the OS when the process dies.
#[must_use = "the lock is released when this is dropped"]
pub struct PlanLock {
    _guard: Box<dyn Send + Sync>,
}

impl PlanLock {
    pub fn new(guard: impl Send + Sync + 'static) -> Self {
        Self {
            _guard: Box::new(guard),
        }
    }
}

impl std::fmt::Debug for PlanLock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PlanLock")
    }
}

/// Persistent state shared by every surface: plans, approvals and runs in
/// the per-user state directory. The CLI, MCP server and desktop app read the
/// same store, so a plan an agent creates appears in the GUI at once.
pub trait StateStore: Send + Sync {
    /// The state directory. The engine adds it to the protected list.
    fn state_dir(&self) -> PathBuf;

    fn save_plan(&self, plan: &Plan) -> PortResult<()>;
    fn load_plan(&self, hash: &PlanHash) -> PortResult<Plan>;
    fn list_plans(&self) -> PortResult<Vec<PlanHash>>;
    /// The file a saved plan lives in, for showing to a human. `None` when
    /// the store has no files (in-memory fakes).
    fn plan_path(&self, _hash: &PlanHash) -> Option<PathBuf> {
        None
    }

    fn save_approval(&self, approval: &Approval) -> PortResult<()>;
    fn load_approval(&self, hash: &PlanHash) -> PortResult<Option<Approval>>;

    /// Replaces the auto-approve policy (`policy.json`). File-backed stores
    /// write it like an approval: atomically, private, links refused.
    fn save_policy(&self, policy: &Policy) -> PortResult<()>;
    /// The stored auto-approve policy, `None` when there is none. A file
    /// that cannot be read or parsed is an error; the engine treats it as
    /// off.
    fn load_policy(&self) -> PortResult<Option<Policy>>;

    /// Replaces the user's settings (`settings.json`). File-backed stores
    /// write it like the policy: atomically, private, links refused.
    fn save_settings(&self, settings: &UserSettings) -> PortResult<()>;
    /// The stored user settings, `None` when there are none. A file that
    /// cannot be read or parsed is an error; the engine then refuses to
    /// scan, plan or apply rather than drop the user's exclusions.
    fn load_settings(&self) -> PortResult<Option<UserSettings>>;

    /// Stores the latest scan, replacing the previous one.
    fn save_scan(&self, scan: &ScanRecord) -> PortResult<()>;
    /// The latest stored scan, or `None` when there is none yet.
    fn load_latest_scan(&self) -> PortResult<Option<ScanRecord>>;

    fn save_run(&self, run: &Run) -> PortResult<()>;
    fn load_run(&self, id: &RunId) -> PortResult<Run>;
    fn list_runs(&self) -> PortResult<Vec<RunId>>;
    /// The file a saved run lives in, for naming it in messages. `None` when
    /// the store has no files (in-memory fakes).
    fn run_path(&self, _id: &RunId) -> Option<PathBuf> {
        None
    }

    /// Takes the exclusive lock of plan `hash` without waiting. Returns
    /// [`PortError::Locked`](super::PortError::Locked) when another holder
    /// has it. File-backed stores use an OS file lock, so a process that dies
    /// holding it does not block later applies.
    fn lock_plan(&self, hash: &PlanHash) -> PortResult<PlanLock>;
}
