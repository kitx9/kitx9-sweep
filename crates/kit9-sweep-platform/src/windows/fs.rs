use std::path::Path;

use kit9_sweep_engine::ports::{DirEntry, FileSystem, FsMeta, PortError, PortResult};

/// Directory walking without following junctions or reparse points, with `\\?\` long paths; identity is volume serial + file index with the link count.
///
/// Never follows symlinks, junctions or reparse points (see the
/// `FileSystem` port contract).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeFileSystem;

impl FileSystem for NativeFileSystem {
    fn symlink_metadata(&self, _path: &Path) -> PortResult<FsMeta> {
        Err(PortError::NotImplemented(
            "windows FileSystem::symlink_metadata",
        ))
    }

    fn read_dir(&self, _path: &Path) -> PortResult<Vec<DirEntry>> {
        Err(PortError::NotImplemented("windows FileSystem::read_dir"))
    }

    fn volume_free_bytes(&self, _path: &Path) -> PortResult<u64> {
        Err(PortError::NotImplemented(
            "windows FileSystem::volume_free_bytes",
        ))
    }
}
