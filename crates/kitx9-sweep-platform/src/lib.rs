//! OS adapters implementing the engine ports.
//!
//! This is the only crate with OS-specific code. Each OS has its own module
//! (`macos/`, `windows/`, `linux/`) selected with `cfg(target_os)`, and each
//! port has its own file per OS so adapters can be developed in parallel.
//! Portable adapters (audit log, state store, clock, tool runner) and the
//! `config.toml` reader live in `common/`.

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
compile_error!("kitx9-sweep supports macOS, Windows and Linux only");

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kitx9_sweep_core::{Os, Timestamp};
use kitx9_sweep_engine::ports::{Approver, PortResult};
use kitx9_sweep_engine::{Engine, Ports};
use kitx9_sweep_rules::{PathVars, RuleSet, RulesError};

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
pub use common::config::{CONFIG_ENV, config_path, load_config, load_config_from, parse_config};
pub use common::env::TEST_TRASH_DIR_ENV;

/// The OS this binary was built for.
pub const CURRENT_OS: Os = native::OS;

/// Directory name used under the per-user state and config roots.
pub const APP_DIR: &str = "kitx9-sweep";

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
        trash: Arc::new(native::trash::NativeTrash::from_env()),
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

/// Total and available bytes on a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VolumeSpace {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// Result of probing macOS Full Disk Access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullDiskAccessStatus {
    Granted,
    Denied,
    Unknown,
}

/// Result of checking for macOS local APFS snapshots on `/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalSnapshotsStatus {
    None,
    Present(usize),
    Unavailable(String),
}

/// Queries total and available bytes on the volume containing `path` without
/// following symlinks, junctions or reparse points.
pub fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    native::doctor::volume_space(path)
}

/// Probes macOS Full Disk Access. Returns `None` on operating systems without
/// Full Disk Access.
pub fn check_full_disk_access() -> Option<FullDiskAccessStatus> {
    native::doctor::check_full_disk_access()
}

/// Checks for local APFS snapshots on `/`. Returns `None` on operating systems
/// without macOS APFS local snapshots.
pub fn check_local_snapshots() -> Option<LocalSnapshotsStatus> {
    native::doctor::check_local_snapshots()
}

/// Local timezone offset from UTC in seconds at `ts` (positive east of UTC).
pub fn local_utc_offset_secs(ts: Timestamp) -> i64 {
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        unix::local_utc_offset_secs(ts)
    }
    #[cfg(target_os = "windows")]
    {
        windows::local_utc_offset_secs(ts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_engine::ports::Clock;

    #[test]
    fn wires_up_on_this_os() {
        let engine = engine().unwrap();
        assert_eq!(engine.os(), CURRENT_OS);
        assert!(state_dir().ends_with(APP_DIR));
        assert!(config_dir().ends_with(APP_DIR));
        assert!(SystemClock.now().unix_ms() > 1_700_000_000_000);
        let offset = local_utc_offset_secs(SystemClock.now());
        assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
        assert!(engine.ports().state.state_dir().ends_with(APP_DIR));
    }
}
