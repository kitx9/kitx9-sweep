use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

use kitx9_sweep_core::{FileIdentity, Timestamp};
use kitx9_sweep_engine::ports::{DirEntry, EntryKind, FileSystem, FsMeta, PortError, PortResult};

use crate::VolumeSpace;

/// Directory walking with `lstat` semantics; identity is `(st_dev, st_ino)` with `st_nlink`.
///
/// Never follows symlinks, junctions or reparse points (see the
/// `FileSystem` port contract). Shared by macOS and Linux.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeFileSystem;

fn map_err(path: &Path, e: std::io::Error) -> PortError {
    let p = path.display().to_string();
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(p),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(p),
        _ => PortError::Io(format!("{p}: {e}")),
    }
}

fn to_meta(m: &fs::Metadata) -> FsMeta {
    let ft = m.file_type();
    let kind = if ft.is_symlink() {
        EntryKind::Link
    } else if ft.is_dir() {
        EntryKind::Dir
    } else if ft.is_file() {
        EntryKind::File
    } else {
        EntryKind::Other
    };
    FsMeta {
        kind,
        identity: FileIdentity {
            device: m.dev(),
            inode: m.ino(),
            nlink: m.nlink(),
            size: m.size(),
            mtime: Timestamp::from_unix_ms(m.mtime() * 1000 + m.mtime_nsec() / 1_000_000),
        },
        // `st_blocks` counts 512-byte units on every Unix.
        allocated: m.blocks() * 512,
    }
}

impl FileSystem for NativeFileSystem {
    fn symlink_metadata(&self, path: &Path) -> PortResult<FsMeta> {
        fs::symlink_metadata(path)
            .map(|m| to_meta(&m))
            .map_err(|e| map_err(path, e))
    }

    fn read_dir(&self, path: &Path) -> PortResult<Vec<DirEntry>> {
        if self.symlink_metadata(path)?.kind == EntryKind::Link {
            return Err(PortError::IsLink(path.display().to_string()));
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(path).map_err(|e| map_err(path, e))? {
            let entry = entry.map_err(|e| map_err(path, e))?;
            let p = entry.path();
            // An entry that vanished mid-walk is simply gone.
            match fs::symlink_metadata(&p) {
                Ok(m) => out.push(DirEntry {
                    path: p,
                    meta: to_meta(&m),
                }),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(map_err(&p, e)),
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    fn volume_free_bytes(&self, path: &Path) -> PortResult<u64> {
        volume_space(path).map(|space| space.free_bytes)
    }

    fn volume_total_bytes(&self, path: &Path) -> PortResult<u64> {
        volume_space(path).map(|space| space.total_bytes)
    }
}

/// Queries total and available bytes on the volume containing `path` using `libc::statvfs`.
///
/// Never follows a symlink at `path`; if `path` is a symlink, queries its parent directory.
pub(crate) fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    let meta = fs::symlink_metadata(path).map_err(|e| map_err(path, e))?;
    let query_path = if meta.file_type().is_symlink() {
        match path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent,
            _ => Path::new("."),
        }
    } else {
        path
    };

    let c_path = CString::new(query_path.as_os_str().as_bytes())
        .map_err(|_| PortError::Io(format!("path contains interior NUL: {}", path.display())))?;
    let mut stat = MaybeUninit::<libc::statvfs>::uninit();

    // SAFETY: `c_path` is a valid NUL-terminated C string and `stat` points to
    // writable, properly aligned storage for `libc::statvfs`.
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), stat.as_mut_ptr()) };
    if rc != 0 {
        return Err(map_err(query_path, std::io::Error::last_os_error()));
    }

    // SAFETY: `libc::statvfs` returned 0, so `stat` has been initialized by the OS.
    let stat = unsafe { stat.assume_init() };
    // Field widths in `libc::statvfs` vary across Unix targets (e.g. `u32` vs `u64`).
    #[allow(clippy::useless_conversion)]
    let (block_size, total_bytes, free_bytes) = {
        let block_size = if stat.f_frsize > 0 {
            u64::from(stat.f_frsize)
        } else {
            u64::from(stat.f_bsize)
        };
        let total = u64::from(stat.f_blocks).saturating_mul(block_size);
        let free = u64::from(stat.f_bavail).saturating_mul(block_size);
        (block_size, total, free)
    };
    let _ = block_size;

    Ok(VolumeSpace {
        total_bytes,
        free_bytes,
    })
}

/// Creates `dir` and missing parents for private state: mode `0700` on new
/// directories. An existing `dir` that is a symlink is refused, never followed.
pub fn create_private_dir(dir: &Path) -> PortResult<()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err(PortError::IsLink(dir.display().to_string()));
        }
        Ok(m) if m.is_dir() => return Ok(()),
        Ok(_) => return Err(PortError::Io(format!("not a directory: {}", dir.display()))),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(map_err(dir, e)),
    }
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    builder.mode(0o700);
    builder.create(dir).map_err(|e| map_err(dir, e))
}

/// Opens `path` for appending, creating it with mode `0600` if missing.
/// `O_NOFOLLOW` makes a symlink at `path` an error (`ELOOP`), so it is
/// refused rather than written through.
pub fn open_private_append(path: &Path) -> PortResult<File> {
    let mut opts = OpenOptions::new();
    opts.append(true).create(true);
    opts.custom_flags(libc::O_NOFOLLOW).mode(0o600);
    opts.open(path).map_err(|e| {
        if e.raw_os_error() == Some(libc::ELOOP) {
            PortError::IsLink(path.display().to_string())
        } else {
            map_err(path, e)
        }
    })
}

/// Opens (creating it `0600` if missing) the lock file at `path` and takes
/// an exclusive `flock` on it without waiting. `O_NOFOLLOW` refuses a link at
/// `path`. The lock belongs to the returned handle: dropping it, or the
/// process dying, releases it. The file itself is never deleted, so a stale
/// file does not mean "locked". Returns [`PortError::Locked`] when another
/// handle holds the lock.
pub fn lock_exclusive(path: &Path) -> PortResult<File> {
    use std::os::fd::AsRawFd;

    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    opts.custom_flags(libc::O_NOFOLLOW).mode(0o600);
    let file = opts.open(path).map_err(|e| {
        if e.raw_os_error() == Some(libc::ELOOP) {
            PortError::IsLink(path.display().to_string())
        } else {
            map_err(path, e)
        }
    })?;
    // SAFETY: the descriptor is valid for the lifetime of `file`.
    let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
    if rc == 0 {
        return Ok(file);
    }
    let e = std::io::Error::last_os_error();
    if e.kind() == ErrorKind::WouldBlock {
        Err(PortError::Locked(path.display().to_string()))
    } else {
        Err(map_err(path, e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn volume_free_and_space_succeed_for_temp_dir() {
        let tmp = std::env::temp_dir();
        let space = volume_space(&tmp).expect("statvfs succeeds on temp_dir");
        assert!(space.total_bytes > 0);
        assert!(space.free_bytes <= space.total_bytes);

        let free = NativeFileSystem
            .volume_free_bytes(&tmp)
            .expect("volume_free_bytes succeeds");
        assert!(free > 0);
    }

    #[test]
    fn volume_space_does_not_follow_dangling_symlink() {
        let dir = std::env::temp_dir().join(format!(
            "kitx9-sweep-statvfs-link-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let link = dir.join("dangling");
        symlink("/nonexistent/kitx9-sweep/target", &link).unwrap();

        // If statvfs followed the symlink, it would fail with NotFound.
        let space = volume_space(&link).expect("queries parent instead of following symlink");
        assert!(space.total_bytes > 0);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn volume_space_returns_not_found_for_missing_path() {
        let err = volume_space(Path::new("/nonexistent/kitx9-sweep/volume-space")).unwrap_err();
        assert!(matches!(err, PortError::NotFound(_)), "{err:?}");
    }
}
