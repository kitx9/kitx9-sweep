use std::path::PathBuf;

use kit9_sweep_core::{Approval, Plan, PlanHash, Run, RunId};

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

    fn save_approval(&self, approval: &Approval) -> PortResult<()>;
    fn load_approval(&self, hash: &PlanHash) -> PortResult<Option<Approval>>;

    fn save_run(&self, run: &Run) -> PortResult<()>;
    fn load_run(&self, id: &RunId) -> PortResult<Run>;
    fn list_runs(&self) -> PortResult<Vec<RunId>>;
}
