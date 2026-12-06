use std::path::Path;

use kitx9_sweep_core::HeldBy;

use super::PortResult;

/// A running process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
}

/// Finds processes that hold files under a directory (open files or working
/// directory): `libproc` on macOS, Restart Manager on Windows, `/proc` on
/// Linux.
pub trait ProcessProbe: Send + Sync {
    /// Processes holding anything at or under `path`.
    fn holders(&self, path: &Path) -> PortResult<Vec<HeldBy>>;

    /// All live processes of the current user, used to protect directories
    /// named after a live process (`<name>-<uid>` and similar).
    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>>;
}
