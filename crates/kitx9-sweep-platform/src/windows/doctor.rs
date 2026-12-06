//! Windows-specific environment probes for `doctor`.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;

use kitx9_sweep_engine::ports::{EntryKind, FileSystem, PortError, PortResult};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

use crate::{FullDiskAccessStatus, LocalSnapshotsStatus, VolumeSpace};

pub fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    let meta = crate::windows::fs::NativeFileSystem.symlink_metadata(path)?;
    // Never follow a symlink, junction or reparse point; query its parent instead.
    let query_dir = if meta.kind == EntryKind::Dir {
        path
    } else {
        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    };

    let wide: Vec<u16> = query_dir
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_bytes_available: u64 = 0;
    let mut total_bytes: u64 = 0;

    // SAFETY: `wide` is NUL-terminated UTF-16; `free_bytes_available` and
    // `total_bytes` are valid writable `u64` outputs.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_bytes_available,
            &mut total_bytes,
            null_mut(),
        )
    };
    if ok == 0 {
        let err = std::io::Error::last_os_error();
        return Err(PortError::Io(format!("{}: {err}", query_dir.display())));
    }
    Ok(VolumeSpace {
        total_bytes,
        free_bytes: free_bytes_available,
    })
}

pub fn check_full_disk_access() -> Option<FullDiskAccessStatus> {
    None
}

pub fn check_local_snapshots() -> Option<LocalSnapshotsStatus> {
    None
}
