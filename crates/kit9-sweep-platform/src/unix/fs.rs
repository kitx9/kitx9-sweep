use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::process::Command;

use kit9_sweep_core::{FileIdentity, Timestamp};
use kit9_sweep_engine::ports::{DirEntry, EntryKind, FileSystem, FsMeta, PortError, PortResult};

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

    /// Uses `df -Pk` (POSIX output, 1024-byte blocks): `unsafe` is forbidden
    /// in this workspace, so `statvfs` is not called directly.
    fn volume_free_bytes(&self, path: &Path) -> PortResult<u64> {
        let out = Command::new("df")
            .args(["-Pk"])
            .arg(path)
            .output()
            .map_err(|e| map_err(path, e))?;
        if !out.status.success() {
            return Err(PortError::Io(format!("df failed for {}", path.display())));
        }
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .nth(1)
            .and_then(|l| l.split_whitespace().nth(3))
            .and_then(|v| v.parse::<u64>().ok())
            .map(|kb| kb * 1024)
            .ok_or_else(|| PortError::Io(format!("cannot parse df output for {}", path.display())))
    }
}
