use std::path::PathBuf;
use std::sync::Arc;

use kitx9_sweep_core::{Os, PlanHash, ScanRecord, Timestamp};
use kitx9_sweep_rules::{PathVars, RuleSet};

use crate::ports::{
    AuditLog, Clock, FileSystem, HostProbe, ProcessProbe, Scheduler, StateStore, ToolRunner, Trash,
};

/// The adapters an engine runs on. The [`crate::ports::Approver`] is not
/// here on purpose: only the `approve` use case takes one, as an argument,
/// so surfaces that must not approve (agent, MCP) simply never have one.
#[derive(Clone)]
pub struct Ports {
    pub fs: Arc<dyn FileSystem>,
    pub trash: Arc<dyn Trash>,
    pub process: Arc<dyn ProcessProbe>,
    pub audit: Arc<dyn AuditLog>,
    pub state: Arc<dyn StateStore>,
    pub clock: Arc<dyn Clock>,
    pub tools: Arc<dyn ToolRunner>,
    pub scheduler: Arc<dyn Scheduler>,
    pub host: Arc<dyn HostProbe>,
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ports").finish_non_exhaustive()
    }
}

/// Entry point for every use case. Cheap to clone.
///
/// Surfaces (CLI, TUI, desktop, MCP, agent) reach the engine only through
/// its use case methods; the ports stay inside the crate, so no surface can
/// write an approval or read the store around the engine's rules.
#[derive(Debug, Clone)]
pub struct Engine {
    ports: Ports,
    rules: Arc<RuleSet>,
    vars: Arc<PathVars>,
    /// Shared by clones, so only the newest saving scan of this engine saves.
    scans: Arc<std::sync::Mutex<crate::usecases::scan::ScanSlot>>,
}

impl Engine {
    /// `vars` carries the running OS and its path variable values, both
    /// supplied by the platform crate.
    pub fn new(ports: Ports, rules: RuleSet, vars: PathVars) -> Self {
        Self {
            ports,
            rules: Arc::new(rules),
            vars: Arc::new(vars),
            scans: Arc::default(),
        }
    }

    pub(crate) fn ports(&self) -> &Ports {
        &self.ports
    }

    pub(crate) fn scans(&self) -> &std::sync::Mutex<crate::usecases::scan::ScanSlot> {
        &self.scans
    }

    /// The engine's wall-clock time.
    pub fn now(&self) -> Timestamp {
        self.ports.clock.now()
    }

    /// The latest stored scan, whatever its age, or `None` when there is
    /// none yet.
    pub fn latest_scan(&self) -> Result<Option<ScanRecord>, crate::EngineError> {
        Ok(self.ports.state.load_latest_scan()?)
    }

    /// The state directory shared by every surface.
    pub fn state_dir(&self) -> PathBuf {
        self.ports.state.state_dir()
    }

    /// The file a saved plan lives in, for showing to a human; `None` when
    /// the store keeps no files.
    pub fn plan_path(&self, hash: &PlanHash) -> Option<PathBuf> {
        self.ports.state.plan_path(hash)
    }

    pub fn rules(&self) -> &RuleSet {
        &self.rules
    }

    pub fn vars(&self) -> &PathVars {
        &self.vars
    }

    pub fn os(&self) -> Os {
        self.vars.os
    }
}
