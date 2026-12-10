use std::path::{Path, PathBuf};

use kitx9_sweep_core::FileIdentity;

use super::PortResult;

/// Kind of a directory entry, as seen without following links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    /// A symlink, a Windows junction, or any other reparse point.
    Link,
    /// Sockets, FIFOs, devices.
    Other,
}

/// Metadata of an entry, read without following links (`lstat`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FsMeta {
    pub kind: EntryKind,
    pub identity: FileIdentity,
    /// Bytes actually allocated on disk (blocks), not the logical size.
    pub allocated: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub path: PathBuf,
    pub meta: FsMeta,
}

/// Read-only file system access.
///
/// # Contract
///
/// * **Never follow symlinks, junctions or reparse points.** Metadata is
///   always `lstat`-style; a link is reported as [`EntryKind::Link`] and is
///   never descended into or resolved. This holds for scanning and for the
///   re-verification before any action.
/// * Paths longer than 260 characters work on Windows (adapters use the
///   `\\?\` form internally).
/// * Permission problems return [`super::PortError::PermissionDenied`] so the
///   engine can map them to exit code 77; they never abort a whole scan.
/// * Implementations never modify anything. Deletion goes only through
///   [`super::Trash`].
pub trait FileSystem: Send + Sync {
    /// Metadata of `path` itself, not of a link target.
    fn symlink_metadata(&self, path: &Path) -> PortResult<FsMeta>;

    /// Entries of a directory, each with link-free metadata. Must fail with
    /// [`super::PortError::IsLink`] if `path` itself is a link.
    fn read_dir(&self, path: &Path) -> PortResult<Vec<DirEntry>>;

    /// Free bytes on the volume containing `path`.
    fn volume_free_bytes(&self, path: &Path) -> PortResult<u64>;

    /// Total bytes of the volume containing `path`.
    fn volume_total_bytes(&self, path: &Path) -> PortResult<u64>;

    /// Reads at most `max` bytes from the start of the regular file at
    /// `path`. A link at `path` fails with [`super::PortError::IsLink`] and
    /// is never followed; anything other than a regular file (a directory,
    /// a FIFO, a device) is an error, so the read can never block.
    fn read_head(&self, path: &Path, max: usize) -> PortResult<Vec<u8>>;

    /// The target stored in the link at `path`, as written (it may be
    /// relative to the link's folder). The target is never resolved or
    /// followed. Fails when `path` is not a link.
    fn read_link(&self, path: &Path) -> PortResult<PathBuf>;

    /// Where the volume containing `path` is mounted (`/`,
    /// `/System/Volumes/Data`, `C:\`). A link at `path` is not followed.
    fn volume_mount_point(&self, path: &Path) -> PortResult<PathBuf>;
}
