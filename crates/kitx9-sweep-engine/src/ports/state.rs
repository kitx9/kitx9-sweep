use std::path::PathBuf;

use kitx9_sweep_core::{Approval, Plan, PlanHash, Run, RunId, ScanRecord};

use super::PortResult;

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

    /// Stores the latest scan, replacing the previous one.
    fn save_scan(&self, scan: &ScanRecord) -> PortResult<()>;
    /// The latest stored scan, or `None` when there is none yet.
    fn load_latest_scan(&self) -> PortResult<Option<ScanRecord>>;

    fn save_run(&self, run: &Run) -> PortResult<()>;
    fn load_run(&self, id: &RunId) -> PortResult<Run>;
    fn list_runs(&self) -> PortResult<Vec<RunId>>;
}
