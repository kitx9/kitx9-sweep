//! In-memory fake adapters for testing use cases without touching disk.
//!
//! Enabled in this crate's tests and, for other crates, with the `testing`
//! feature. [`FakeWorld::new`] wires every fake into an [`Engine`] and keeps
//! typed handles so tests can arrange state and assert on effects.

mod approver;
mod audit;
mod clock;
mod fs;
mod host;
mod process;
mod scheduler;
mod state;
mod tool;
mod trash;

use std::sync::Arc;

use kitx9_sweep_core::{Os, Timestamp};
use kitx9_sweep_rules::{PathVars, RuleSet, Var};

pub use approver::FakeApprover;
pub use audit::MemoryAuditLog;
pub use clock::FixedClock;
pub use fs::FakeFileSystem;
pub use host::FakeHostProbe;
pub use process::FakeProcessProbe;
pub use scheduler::FakeScheduler;
pub use state::MemoryStateStore;
pub use tool::FakeToolRunner;
pub use trash::FakeTrash;

use crate::{Engine, Ports};

/// Fixed start time for fake clocks: 2026-12-06T00:00:00Z.
pub const FAKE_EPOCH: Timestamp = Timestamp::from_unix_ms(1_796_515_200_000);

/// Every fake, plus the engine wired to them.
#[derive(Debug, Clone)]
pub struct FakeWorld {
    pub engine: Engine,
    pub fs: Arc<FakeFileSystem>,
    pub trash: Arc<FakeTrash>,
    pub process: Arc<FakeProcessProbe>,
    pub audit: Arc<MemoryAuditLog>,
    pub state: Arc<MemoryStateStore>,
    pub clock: Arc<FixedClock>,
    pub tools: Arc<FakeToolRunner>,
    pub scheduler: Arc<FakeScheduler>,
    pub host: Arc<FakeHostProbe>,
}

impl FakeWorld {
    /// A Linux-flavored world with home `/home/u` and the embedded rules.
    pub fn new() -> Self {
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp")
            .with(Var::Downloads, "/home/u/Downloads");
        Self::with(vars, RuleSet::embedded().expect("embedded rules are valid"))
    }

    /// A macOS-flavored world with home `/Users/u` and the embedded rules.
    pub fn macos() -> Self {
        let vars = PathVars::new(Os::Macos)
            .with(Var::Home, "/Users/u")
            .with(Var::Cache, "/Users/u/Library/Caches")
            .with(Var::Config, "/Users/u/Library/Preferences")
            .with(Var::Data, "/Users/u/Library/Application Support")
            .with(Var::Temp, "/tmp")
            .with(Var::Downloads, "/Users/u/Downloads");
        Self::with(vars, RuleSet::embedded().expect("embedded rules are valid"))
    }

    pub fn with(vars: PathVars, rules: RuleSet) -> Self {
        let fs = Arc::new(FakeFileSystem::new());
        let trash = Arc::new(FakeTrash::new(fs.clone()));
        let process = Arc::new(FakeProcessProbe::default());
        let audit = Arc::new(MemoryAuditLog::default());
        let state = Arc::new(MemoryStateStore::new("/home/u/.local/state/kitx9-sweep"));
        let clock = Arc::new(FixedClock::new(FAKE_EPOCH));
        let tools = Arc::new(FakeToolRunner::default());
        let scheduler = Arc::new(FakeScheduler::default());
        let host = Arc::new(FakeHostProbe::default());
        let ports = Ports {
            fs: fs.clone(),
            trash: trash.clone(),
            process: process.clone(),
            audit: audit.clone(),
            state: state.clone(),
            clock: clock.clone(),
            tools: tools.clone(),
            scheduler: scheduler.clone(),
            host: host.clone(),
        };
        Self {
            engine: Engine::new(ports, rules, vars),
            fs,
            trash,
            process,
            audit,
            state,
            clock,
            tools,
            scheduler,
            host,
        }
    }
}

impl Default for FakeWorld {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests;
