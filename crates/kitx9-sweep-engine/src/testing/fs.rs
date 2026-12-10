use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kitx9_sweep_core::{FileIdentity, Timestamp};

use crate::ports::{DirEntry, EntryKind, FileSystem, FsMeta, PortError, PortResult};

/// An in-memory tree. Parents are created implicitly. Links are stored as
/// [`EntryKind::Link`] nodes and, per the port contract, never followed.
#[derive(Debug)]
pub struct FakeFileSystem {
    inner: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    nodes: BTreeMap<PathBuf, FsMeta>,
    next_inode: u64,
    free_bytes: u64,
    total_bytes: u64,
    denied: Vec<PathBuf>,
    contents: BTreeMap<PathBuf, Vec<u8>>,
    link_targets: BTreeMap<PathBuf, PathBuf>,
}

const BLOCK: u64 = 4096;

impl FakeFileSystem {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(Inner {
                next_inode: 1,
                free_bytes: 10 * 1024 * 1024 * 1024,
                total_bytes: 100 * 1024 * 1024 * 1024,
                ..Inner::default()
            }),
        }
    }

    fn insert(
        &self,
        path: &Path,
        kind: EntryKind,
        size: u64,
        nlink: u64,
        mtime: Timestamp,
    ) -> FileIdentity {
        let mut inner = self.inner.lock().unwrap();
        for ancestor in path.ancestors().skip(1) {
            if ancestor.as_os_str().is_empty() || inner.nodes.contains_key(ancestor) {
                continue;
            }
            let id = inner.alloc(0, 1, mtime);
            inner.nodes.insert(
                ancestor.to_owned(),
                FsMeta {
                    kind: EntryKind::Dir,
                    identity: id,
                    allocated: 0,
                },
            );
        }
        let identity = inner.alloc(size, nlink, mtime);
        let allocated = if kind == EntryKind::File {
            size.div_ceil(BLOCK) * BLOCK
        } else {
            0
        };
        inner.nodes.insert(
            path.to_owned(),
            FsMeta {
                kind,
                identity,
                allocated,
            },
        );
        identity
    }

    pub fn add_dir(&self, path: impl AsRef<Path>) -> FileIdentity {
        self.insert(path.as_ref(), EntryKind::Dir, 0, 1, super::FAKE_EPOCH)
    }

    pub fn add_file(&self, path: impl AsRef<Path>, size: u64) -> FileIdentity {
        self.insert(path.as_ref(), EntryKind::File, size, 1, super::FAKE_EPOCH)
    }

    /// Adds a file sharing `identity` (a hardlink): same device and inode,
    /// with the link count bumped on every link.
    pub fn add_hardlink(&self, path: impl AsRef<Path>, target: impl AsRef<Path>) {
        let mut inner = self.inner.lock().unwrap();
        let mut meta = *inner
            .nodes
            .get(target.as_ref())
            .expect("hardlink target exists");
        meta.identity.nlink += 1;
        let (dev, ino) = (meta.identity.device, meta.identity.inode);
        for m in inner.nodes.values_mut() {
            if m.identity.device == dev && m.identity.inode == ino {
                m.identity.nlink = meta.identity.nlink;
            }
        }
        inner.nodes.insert(path.as_ref().to_owned(), meta);
    }

    /// Adds a symlink, junction or reparse point.
    pub fn add_link(&self, path: impl AsRef<Path>) {
        self.insert(path.as_ref(), EntryKind::Link, 0, 1, super::FAKE_EPOCH);
    }

    /// Adds a link whose stored target is `target` (read with
    /// [`FileSystem::read_link`], never followed).
    pub fn add_link_to(&self, path: impl AsRef<Path>, target: impl AsRef<Path>) {
        self.add_link(path.as_ref());
        self.inner
            .lock()
            .unwrap()
            .link_targets
            .insert(path.as_ref().to_owned(), target.as_ref().to_owned());
    }

    /// Adds a file holding `contents` (readable with
    /// [`FileSystem::read_head`]).
    pub fn add_file_with(&self, path: impl AsRef<Path>, contents: impl Into<Vec<u8>>) {
        let contents = contents.into();
        self.add_file(path.as_ref(), contents.len() as u64);
        self.inner
            .lock()
            .unwrap()
            .contents
            .insert(path.as_ref().to_owned(), contents);
    }

    pub fn set_mtime(&self, path: impl AsRef<Path>, mtime: Timestamp) {
        if let Some(m) = self.inner.lock().unwrap().nodes.get_mut(path.as_ref()) {
            m.identity.mtime = mtime;
        }
    }

    /// Makes reads of `path` (and below) fail with permission denied.
    pub fn deny(&self, path: impl AsRef<Path>) {
        self.inner
            .lock()
            .unwrap()
            .denied
            .push(path.as_ref().to_owned());
    }

    pub fn set_free_bytes(&self, bytes: u64) {
        self.inner.lock().unwrap().free_bytes = bytes;
    }

    pub fn set_total_bytes(&self, bytes: u64) {
        self.inner.lock().unwrap().total_bytes = bytes;
    }

    /// Removes `path` and everything under it; returns the removed entries.
    pub fn remove_tree(&self, path: &Path) -> Vec<(PathBuf, FsMeta)> {
        let mut inner = self.inner.lock().unwrap();
        let keys: Vec<PathBuf> = inner
            .nodes
            .keys()
            .filter(|k| k.starts_with(path))
            .cloned()
            .collect();
        keys.into_iter()
            .filter_map(|k| inner.nodes.remove(&k).map(|m| (k, m)))
            .collect()
    }

    /// Re-inserts entries removed by [`Self::remove_tree`], moved from
    /// `from` to `to`.
    pub fn insert_tree(&self, entries: Vec<(PathBuf, FsMeta)>, from: &Path, to: &Path) {
        let mut inner = self.inner.lock().unwrap();
        for (p, m) in entries {
            let rel = p.strip_prefix(from).unwrap_or(&p);
            inner.nodes.insert(to.join(rel), m);
        }
    }

    pub fn exists(&self, path: impl AsRef<Path>) -> bool {
        self.inner.lock().unwrap().nodes.contains_key(path.as_ref())
    }
}

impl Default for FakeFileSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl Inner {
    fn alloc(&mut self, size: u64, nlink: u64, mtime: Timestamp) -> FileIdentity {
        let inode = self.next_inode;
        self.next_inode += 1;
        FileIdentity {
            device: 1,
            inode,
            nlink,
            size,
            mtime,
        }
    }

    fn check_denied(&self, path: &Path) -> PortResult<()> {
        if self.denied.iter().any(|d| path.starts_with(d)) {
            return Err(PortError::PermissionDenied(path.display().to_string()));
        }
        Ok(())
    }
}

impl FileSystem for FakeFileSystem {
    fn symlink_metadata(&self, path: &Path) -> PortResult<FsMeta> {
        let inner = self.inner.lock().unwrap();
        inner.check_denied(path)?;
        inner
            .nodes
            .get(path)
            .copied()
            .ok_or_else(|| PortError::NotFound(path.display().to_string()))
    }

    fn read_dir(&self, path: &Path) -> PortResult<Vec<DirEntry>> {
        let inner = self.inner.lock().unwrap();
        inner.check_denied(path)?;
        let meta = inner
            .nodes
            .get(path)
            .ok_or_else(|| PortError::NotFound(path.display().to_string()))?;
        match meta.kind {
            EntryKind::Dir => {}
            EntryKind::Link => return Err(PortError::IsLink(path.display().to_string())),
            _ => {
                return Err(PortError::Io(format!(
                    "not a directory: {}",
                    path.display()
                )));
            }
        }
        Ok(inner
            .nodes
            .iter()
            .filter(|(p, _)| p.parent() == Some(path))
            .map(|(p, m)| DirEntry {
                path: p.clone(),
                meta: *m,
            })
            .collect())
    }

    fn read_head(&self, path: &Path, max: usize) -> PortResult<Vec<u8>> {
        let inner = self.inner.lock().unwrap();
        inner.check_denied(path)?;
        let meta = inner
            .nodes
            .get(path)
            .ok_or_else(|| PortError::NotFound(path.display().to_string()))?;
        match meta.kind {
            EntryKind::File => {}
            EntryKind::Link => return Err(PortError::IsLink(path.display().to_string())),
            _ => return Err(PortError::Io(format!("not a file: {}", path.display()))),
        }
        let data = inner.contents.get(path).map(Vec::as_slice).unwrap_or(&[]);
        Ok(data[..data.len().min(max)].to_vec())
    }

    fn read_link(&self, path: &Path) -> PortResult<PathBuf> {
        let inner = self.inner.lock().unwrap();
        inner.check_denied(path)?;
        let meta = inner
            .nodes
            .get(path)
            .ok_or_else(|| PortError::NotFound(path.display().to_string()))?;
        if meta.kind != EntryKind::Link {
            return Err(PortError::Io(format!("not a link: {}", path.display())));
        }
        inner
            .link_targets
            .get(path)
            .cloned()
            .ok_or_else(|| PortError::Io(format!("unreadable link: {}", path.display())))
    }

    fn volume_free_bytes(&self, _path: &Path) -> PortResult<u64> {
        Ok(self.inner.lock().unwrap().free_bytes)
    }

    fn volume_total_bytes(&self, _path: &Path) -> PortResult<u64> {
        Ok(self.inner.lock().unwrap().total_bytes)
    }

    fn volume_mount_point(&self, _path: &Path) -> PortResult<PathBuf> {
        Ok(PathBuf::from("/"))
    }
}
