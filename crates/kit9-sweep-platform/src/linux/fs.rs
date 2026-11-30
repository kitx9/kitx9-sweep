use std::path::Path;

use kit9_sweep_engine::ports::{DirEntry, FileSystem, FsMeta, PortError, PortResult};

/// Directory walking with `lstat` semantics; identity is `(st_dev, st_ino)` with `st_nlink`.
///
/// Never follows symlinks, junctions or reparse points (see the
/// `FileSystem` port contract).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeFileSystem;

impl FileSystem for NativeFileSystem {
    fn symlink_metadata(&self, _path: &Path) -> PortResult<FsMeta> {
        Err(PortError::NotImplemented(
            "linux FileSystem::symlink_metadata",
        ))
    }

    fn read_dir(&self, _path: &Path) -> PortResult<Vec<DirEntry>> {
        Err(PortError::NotImplemented("linux FileSystem::read_dir"))
    }

    fn volume_free_bytes(&self, _path: &Path) -> PortResult<u64> {
        Err(PortError::NotImplemented(
            "linux FileSystem::volume_free_bytes",
        ))
    }
}
