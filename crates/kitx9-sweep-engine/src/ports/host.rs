use std::path::{Path, PathBuf};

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

/// What probing the state directory found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateDirProbe {
    Writable,
    Symlink,
    NotDir,
    Unwritable(String),
}

/// Environment probes behind `doctor`. Read-only apart from the state
/// directory probe, which may create the directory and a short-lived probe
/// file inside it.
pub trait HostProbe: Send + Sync {
    /// Full Disk Access; `None` on operating systems without it.
    fn full_disk_access(&self) -> Option<FullDiskAccessStatus>;

    /// Local APFS snapshots; `None` on operating systems without them.
    fn local_snapshots(&self) -> Option<LocalSnapshotsStatus>;

    /// Whether `dir` is a real, writable directory. Never follows a link.
    fn probe_state_dir(&self, dir: &Path) -> StateDirProbe;

    /// The per-user config directory, for showing to a human.
    fn config_dir(&self) -> PathBuf;
}
