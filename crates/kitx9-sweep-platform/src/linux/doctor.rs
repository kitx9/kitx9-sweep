//! Linux-specific environment probes for `doctor`.

use std::path::Path;

use kitx9_sweep_engine::ports::PortResult;

use crate::{FullDiskAccessStatus, LocalSnapshotsStatus, VolumeSpace};

pub fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    crate::unix::fs::volume_space(path)
}

pub fn check_full_disk_access() -> Option<FullDiskAccessStatus> {
    None
}

pub fn check_local_snapshots() -> Option<LocalSnapshotsStatus> {
    None
}
