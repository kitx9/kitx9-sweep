use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

use kitx9_sweep_core::{Approval, Plan, PlanHash, Run, RunId, ScanRecord};

use crate::ports::{PortError, PortResult, StateStore};

#[derive(Debug)]
pub struct MemoryStateStore {
    dir: PathBuf,
    inner: Mutex<StateInner>,
}

#[derive(Debug, Default)]
struct StateInner {
    plans: BTreeMap<PlanHash, Plan>,
    approvals: BTreeMap<PlanHash, Approval>,
    runs: BTreeMap<RunId, Run>,
    scan: Option<ScanRecord>,
}

impl MemoryStateStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            inner: Mutex::new(StateInner::default()),
        }
    }
}

impl StateStore for MemoryStateStore {
    fn state_dir(&self) -> PathBuf {
        self.dir.clone()
    }

    fn save_plan(&self, plan: &Plan) -> PortResult<()> {
        self.inner
            .lock()
            .unwrap()
            .plans
            .insert(plan.plan_hash.clone(), plan.clone());
        Ok(())
    }

    fn load_plan(&self, hash: &PlanHash) -> PortResult<Plan> {
        self.inner
            .lock()
            .unwrap()
            .plans
            .get(hash)
            .cloned()
            .ok_or_else(|| PortError::NotFound(hash.to_string()))
    }

    fn list_plans(&self) -> PortResult<Vec<PlanHash>> {
        Ok(self.inner.lock().unwrap().plans.keys().cloned().collect())
    }

    fn save_approval(&self, approval: &Approval) -> PortResult<()> {
        self.inner
            .lock()
            .unwrap()
            .approvals
            .insert(approval.plan_hash.clone(), approval.clone());
        Ok(())
    }

    fn load_approval(&self, hash: &PlanHash) -> PortResult<Option<Approval>> {
        Ok(self.inner.lock().unwrap().approvals.get(hash).cloned())
    }

    fn save_scan(&self, scan: &ScanRecord) -> PortResult<()> {
        self.inner.lock().unwrap().scan = Some(scan.clone());
        Ok(())
    }

    fn load_latest_scan(&self) -> PortResult<Option<ScanRecord>> {
        Ok(self.inner.lock().unwrap().scan.clone())
    }

    fn save_run(&self, run: &Run) -> PortResult<()> {
        self.inner
            .lock()
            .unwrap()
            .runs
            .insert(run.id.clone(), run.clone());
        Ok(())
    }

    fn load_run(&self, id: &RunId) -> PortResult<Run> {
        self.inner
            .lock()
            .unwrap()
            .runs
            .get(id)
            .cloned()
            .ok_or_else(|| PortError::NotFound(id.to_string()))
    }

    fn list_runs(&self) -> PortResult<Vec<RunId>> {
        Ok(self.inner.lock().unwrap().runs.keys().cloned().collect())
    }
}
