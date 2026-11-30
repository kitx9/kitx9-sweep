use std::path::PathBuf;

use kit9_sweep_core::{Approval, Plan, PlanHash, Run, RunId};
use kit9_sweep_engine::ports::{PortError, PortResult, StateStore};

/// JSON files in the per-user state directory:
/// `plans/<hash>.json`, `approvals/<hash>.json`, `runs/<run-id>.json`.
/// Implemented in M2.
#[derive(Debug)]
pub struct FsStateStore {
    dir: PathBuf,
}

impl FsStateStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

const TODO: PortError = PortError::NotImplemented("FsStateStore");

impl StateStore for FsStateStore {
    fn state_dir(&self) -> PathBuf {
        self.dir.clone()
    }

    fn save_plan(&self, _plan: &Plan) -> PortResult<()> {
        Err(TODO)
    }

    fn load_plan(&self, _hash: &PlanHash) -> PortResult<Plan> {
        Err(TODO)
    }

    fn list_plans(&self) -> PortResult<Vec<PlanHash>> {
        Err(TODO)
    }

    fn save_approval(&self, _approval: &Approval) -> PortResult<()> {
        Err(TODO)
    }

    fn load_approval(&self, _hash: &PlanHash) -> PortResult<Option<Approval>> {
        Err(TODO)
    }

    fn save_run(&self, _run: &Run) -> PortResult<()> {
        Err(TODO)
    }

    fn load_run(&self, _id: &RunId) -> PortResult<Run> {
        Err(TODO)
    }

    fn list_runs(&self) -> PortResult<Vec<RunId>> {
        Err(TODO)
    }
}
