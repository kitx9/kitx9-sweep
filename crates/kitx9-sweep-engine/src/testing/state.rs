use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::{Approval, Plan, PlanHash, Run, RunId, ScanRecord};

use crate::ports::{PlanLock, PortError, PortResult, StateStore};

#[derive(Debug)]
pub struct MemoryStateStore {
    dir: PathBuf,
    inner: Mutex<StateInner>,
    locks: Arc<Mutex<BTreeSet<PlanHash>>>,
}

/// Releases the in-memory lock of one plan when dropped.
struct MemoryLockGuard {
    locks: Arc<Mutex<BTreeSet<PlanHash>>>,
    hash: PlanHash,
}

impl Drop for MemoryLockGuard {
    fn drop(&mut self) {
        self.locks.lock().unwrap().remove(&self.hash);
    }
}

#[derive(Debug, Default)]
struct StateInner {
    plans: BTreeMap<PlanHash, Plan>,
    approvals: BTreeMap<PlanHash, Approval>,
    runs: BTreeMap<RunId, Run>,
    unreadable_runs: BTreeSet<RunId>,
    scan: Option<ScanRecord>,
}

impl MemoryStateStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            inner: Mutex::new(StateInner::default()),
            locks: Arc::default(),
        }
    }
}

impl MemoryStateStore {
    /// Makes run `id` show up in `list_runs` but fail to load, like a corrupt
    /// run file.
    pub fn add_unreadable_run(&self, id: &str) {
        self.inner
            .lock()
            .unwrap()
            .unreadable_runs
            .insert(RunId(id.to_owned()));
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
        let inner = self.inner.lock().unwrap();
        if inner.unreadable_runs.contains(id) {
            return Err(PortError::Io(format!("{id}: corrupt run file")));
        }
        inner
            .runs
            .get(id)
            .cloned()
            .ok_or_else(|| PortError::NotFound(id.to_string()))
    }

    fn list_runs(&self) -> PortResult<Vec<RunId>> {
        let inner = self.inner.lock().unwrap();
        let mut ids: Vec<RunId> = inner.runs.keys().cloned().collect();
        ids.extend(inner.unreadable_runs.iter().cloned());
        ids.sort();
        Ok(ids)
    }

    fn lock_plan(&self, hash: &PlanHash) -> PortResult<PlanLock> {
        if !self.locks.lock().unwrap().insert(hash.clone()) {
            return Err(PortError::Locked(hash.to_string()));
        }
        Ok(PlanLock::new(MemoryLockGuard {
            locks: Arc::clone(&self.locks),
            hash: hash.clone(),
        }))
    }
}
