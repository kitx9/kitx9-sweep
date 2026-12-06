use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::ports::{FullDiskAccessStatus, HostProbe, LocalSnapshotsStatus, StateDirProbe};

#[derive(Debug)]
struct Inner {
    full_disk_access: Option<FullDiskAccessStatus>,
    local_snapshots: Option<LocalSnapshotsStatus>,
    state_dir: StateDirProbe,
}

/// Canned probe answers. Touches no real directory.
#[derive(Debug)]
pub struct FakeHostProbe {
    inner: Mutex<Inner>,
}

impl Default for FakeHostProbe {
    /// A host without macOS-only checks and a writable state directory.
    fn default() -> Self {
        Self {
            inner: Mutex::new(Inner {
                full_disk_access: None,
                local_snapshots: None,
                state_dir: StateDirProbe::Writable,
            }),
        }
    }
}

impl FakeHostProbe {
    pub fn set_full_disk_access(&self, status: Option<FullDiskAccessStatus>) {
        self.inner.lock().unwrap().full_disk_access = status;
    }

    pub fn set_local_snapshots(&self, status: Option<LocalSnapshotsStatus>) {
        self.inner.lock().unwrap().local_snapshots = status;
    }

    pub fn set_state_dir(&self, probe: StateDirProbe) {
        self.inner.lock().unwrap().state_dir = probe;
    }
}

impl HostProbe for FakeHostProbe {
    fn full_disk_access(&self) -> Option<FullDiskAccessStatus> {
        self.inner.lock().unwrap().full_disk_access
    }

    fn local_snapshots(&self) -> Option<LocalSnapshotsStatus> {
        self.inner.lock().unwrap().local_snapshots.clone()
    }

    fn probe_state_dir(&self, _dir: &Path) -> StateDirProbe {
        self.inner.lock().unwrap().state_dir.clone()
    }

    fn config_dir(&self) -> PathBuf {
        PathBuf::from("/home/u/.config/kitx9-sweep")
    }
}
