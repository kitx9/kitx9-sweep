//! The real [`HostProbe`]: OS probes from the native module plus the
//! portable state directory check.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use kitx9_sweep_engine::ports::{
    FullDiskAccessStatus, HostProbe, LocalSnapshotsStatus, StateDirProbe,
};

use crate::native;

#[derive(Debug, Clone, Copy, Default)]
pub struct NativeHostProbe;

impl HostProbe for NativeHostProbe {
    fn full_disk_access(&self) -> Option<FullDiskAccessStatus> {
        native::doctor::check_full_disk_access()
    }

    fn local_snapshots(&self) -> Option<LocalSnapshotsStatus> {
        native::doctor::check_local_snapshots()
    }

    fn probe_state_dir(&self, dir: &Path) -> StateDirProbe {
        probe_state_dir(dir)
    }

    fn config_dir(&self) -> PathBuf {
        crate::config_dir()
    }
}

/// Checks whether `state_dir` is a real, writable directory without
/// following symlinks.
pub fn probe_state_dir(state_dir: &Path) -> StateDirProbe {
    match fs::symlink_metadata(state_dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return StateDirProbe::Symlink;
            }
            if !meta.file_type().is_dir() {
                return StateDirProbe::NotDir;
            }
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {
            if let Err(create_err) = fs::create_dir_all(state_dir) {
                return StateDirProbe::Unwritable(create_err.to_string());
            }
            match fs::symlink_metadata(state_dir) {
                Ok(meta) if meta.file_type().is_symlink() => return StateDirProbe::Symlink,
                Ok(meta) if !meta.file_type().is_dir() => return StateDirProbe::NotDir,
                Ok(_) => {}
                Err(meta_err) => return StateDirProbe::Unwritable(meta_err.to_string()),
            }
        }
        Err(e) => return StateDirProbe::Unwritable(e.to_string()),
    }

    let probe = state_dir.join(format!(".doctor-write-probe-{}", std::process::id()));
    match OpenOptions::new().write(true).create_new(true).open(&probe) {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            StateDirProbe::Writable
        }
        Err(e) => StateDirProbe::Unwritable(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_state_dir_handles_real_dir_and_regular_file() {
        let base = std::env::temp_dir().join(format!(
            "kitx9-sweep-doctor-state-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let dir = base.join("state");
        assert_eq!(probe_state_dir(&dir), StateDirProbe::Writable);

        let file = base.join("not-a-dir");
        fs::write(&file, b"x").unwrap();
        assert_eq!(probe_state_dir(&file), StateDirProbe::NotDir);

        let _ = fs::remove_dir_all(&base);
    }
}
