use std::sync::Arc;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, RuleSet};

use crate::ports::{
    AuditLog, Clock, FileSystem, ProcessProbe, Scheduler, StateStore, ToolRunner, Trash,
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
}

impl std::fmt::Debug for Ports {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ports").finish_non_exhaustive()
    }
}

/// Entry point for every use case. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Engine {
    ports: Ports,
    rules: Arc<RuleSet>,
    vars: Arc<PathVars>,
}

impl Engine {
    /// `vars` carries the running OS and its path variable values, both
    /// supplied by the platform crate.
    pub fn new(ports: Ports, rules: RuleSet, vars: PathVars) -> Self {
        Self {
            ports,
            rules: Arc::new(rules),
            vars: Arc::new(vars),
        }
    }

    pub fn ports(&self) -> &Ports {
        &self.ports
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
