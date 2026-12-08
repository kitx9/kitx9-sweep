//! Linux-specific environment probes for `doctor`.

use std::path::{Path, PathBuf};

use kitx9_sweep_engine::ports::PortResult;

use crate::{FullDiskAccessStatus, LocalSnapshotsStatus, VolumeSpace};

pub fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    crate::unix::fs::volume_space(path)
}

/// Where the volume holding `path` is mounted: the outermost ancestor on the
/// same device.
pub fn volume_mount_point(path: &Path) -> PortResult<PathBuf> {
    crate::unix::fs::mount_point_by_device(path)
}

pub fn check_full_disk_access() -> Option<FullDiskAccessStatus> {
    None
}

pub fn check_local_snapshots() -> Option<LocalSnapshotsStatus> {
    None
}
