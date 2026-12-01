//! OS adapters implementing the engine ports.
//!
//! This is the only crate with OS-specific code. Each OS has its own module
//! (`macos/`, `windows/`, `linux/`) selected with `cfg(target_os)`, and each
//! port has its own file per OS so adapters can be developed in parallel.
//! Portable adapters (audit log, state store, clock, tool runner) live in
//! `common/`.
//!
//! M0 adapters are stubs that return `PortError::NotImplemented`, except the
//! system clock and the path variables.

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
compile_error!("kit9-sweep supports macOS, Windows and Linux only");

use std::path::PathBuf;
use std::sync::Arc;

use kit9_sweep_core::Os;
use kit9_sweep_engine::ports::Approver;
use kit9_sweep_engine::{Engine, Ports};
use kit9_sweep_rules::{PathVars, RuleSet, RulesError};

pub mod common;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(target_os = "linux")]
use linux as native;
#[cfg(target_os = "macos")]
use macos as native;
#[cfg(target_os = "windows")]
use windows as native;

pub use common::clock::SystemClock;

/// The OS this binary was built for.
pub const CURRENT_OS: Os = native::OS;

/// Directory name used under the per-user state and config roots.
pub const APP_DIR: &str = "kit9-sweep";

/// Path variable values for rule templates on this machine.
pub fn path_vars() -> PathVars {
    native::paths::path_vars()
}

/// Per-user state directory (plans, approvals, runs, audit log). Falls back
/// to the temp directory only when no home directory can be determined.
pub fn state_dir() -> PathBuf {
    native::paths::state_root()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_DIR)
}

/// Per-user config directory (`config.toml`, `policy.toml`).
pub fn config_dir() -> PathBuf {
    native::paths::config_root()
        .unwrap_or_else(std::env::temp_dir)
        .join(APP_DIR)
}

/// The real adapters for this OS.
pub fn ports() -> Ports {
    let state_dir = state_dir();
    Ports {
        fs: Arc::new(native::fs::NativeFileSystem),
        trash: Arc::new(native::trash::NativeTrash),
        process: Arc::new(native::process::NativeProcessProbe),
        audit: Arc::new(common::audit::JsonlAuditLog::new(
            state_dir.join("audit.jsonl"),
        )),
        state: Arc::new(common::state::FsStateStore::new(state_dir)),
        clock: Arc::new(SystemClock),
        tools: Arc::new(common::tool::ProcessToolRunner),
        scheduler: Arc::new(native::scheduler::NativeScheduler),
    }
}

/// The OS biometric approver (Touch ID, Windows Hello), if the OS has one.
/// Linux has none; approval there uses the TTY, TUI or GUI.
pub fn biometric_approver() -> Option<Box<dyn Approver>> {
    native::approver::biometric()
}

/// An engine wired to the real adapters and the embedded rules.
pub fn engine() -> Result<Engine, RulesError> {
    Ok(Engine::new(ports(), RuleSet::embedded()?, path_vars()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit9_sweep_engine::ports::Clock;

    #[test]
    fn wires_up_on_this_os() {
        let engine = engine().unwrap();
        assert_eq!(engine.os(), CURRENT_OS);
        assert!(state_dir().ends_with(APP_DIR));
        assert!(config_dir().ends_with(APP_DIR));
        assert!(SystemClock.now().unix_ms() > 1_700_000_000_000);
        assert!(engine.ports().state.state_dir().ends_with(APP_DIR));
    }
}
