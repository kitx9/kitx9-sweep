use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::{Timestamp, TrashTicket};

use super::FakeFileSystem;
use crate::ports::{EntryKind, FileSystem, PortError, PortResult, Trash};

/// A trash backed by a [`FakeFileSystem`]: trashing moves the subtree under
/// `/.fake-trash/<n>`, restore moves it back, purge drops it. Tickets are
/// matched by `trash_path`; like the real adapters, restore and purge act on
/// whatever is there, so identity checks are the engine's job.
#[derive(Debug)]
pub struct FakeTrash {
    fs: Arc<FakeFileSystem>,
    inner: Mutex<TrashInner>,
}

#[derive(Debug, Default)]
struct TrashInner {
    counter: u64,
    tickets: Vec<TrashTicket>,
    purged: Vec<TrashTicket>,
    fail_on: Vec<PathBuf>,
    panic_on: Vec<PathBuf>,
}

impl FakeTrash {
    pub fn new(fs: Arc<FakeFileSystem>) -> Self {
        Self {
            fs,
            inner: Mutex::new(TrashInner::default()),
        }
    }

    /// Makes `move_to_trash(path)` fail with an I/O error.
    pub fn fail_on(&self, path: impl AsRef<Path>) {
        self.inner
            .lock()
            .unwrap()
            .fail_on
            .push(path.as_ref().to_owned());
    }

    /// Makes `move_to_trash(path)` panic before it moves anything, to
    /// simulate an apply that is killed partway through.
    pub fn panic_on(&self, path: impl AsRef<Path>) {
        self.inner
            .lock()
            .unwrap()
            .panic_on
            .push(path.as_ref().to_owned());
    }

    /// Tickets currently in the trash.
    pub fn tickets(&self) -> Vec<TrashTicket> {
        self.inner.lock().unwrap().tickets.clone()
    }

    pub fn purged(&self) -> Vec<TrashTicket> {
        self.inner.lock().unwrap().purged.clone()
    }
}

impl Trash for FakeTrash {
    fn move_to_trash(
        &self,
        path: &Path,
        now: Timestamp,
        bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket> {
        let panic_here = self
            .inner
            .lock()
            .unwrap()
            .panic_on
            .iter()
            .any(|p| p == path);
        // Outside the lock, so the fake stays usable after the panic.
        assert!(!panic_here, "injected crash: {}", path.display());
        let mut inner = self.inner.lock().unwrap();
        if inner.fail_on.iter().any(|p| p == path) {
            return Err(PortError::Io(format!(
                "injected failure: {}",
                path.display()
            )));
        }
        // lstat only: a link is trashed as the link itself.
        let meta = self.fs.symlink_metadata(path)?;
        let entries = if meta.kind == EntryKind::Link {
            self.fs.remove_tree(path).into_iter().take(1).collect()
        } else {
            self.fs.remove_tree(path)
        };
        inner.counter += 1;
        let trash_path = PathBuf::from(format!("/.fake-trash/{}", inner.counter));
        self.fs.insert_tree(entries, path, &trash_path);
        let mut ticket = TrashTicket::new(
            path.display().to_string(),
            trash_path.display().to_string(),
            now,
            bytes_reclaimable,
        );
        ticket.identity = self
            .fs
            .symlink_metadata(&trash_path)
            .ok()
            .map(|m| m.identity);
        inner.tickets.push(ticket.clone());
        Ok(ticket)
    }

    fn restore(&self, ticket: &TrashTicket) -> PortResult<()> {
        let mut inner = self.inner.lock().unwrap();
        let idx = inner
            .tickets
            .iter()
            .position(|t| t.trash_path == ticket.trash_path)
            .ok_or_else(|| PortError::NotFound(ticket.trash_path.clone()))?;
        let original = PathBuf::from(&ticket.original_path);
        if self.fs.exists(&original) {
            return Err(PortError::Io(format!(
                "original path is occupied: {}",
                original.display()
            )));
        }
        let trash_path = PathBuf::from(&ticket.trash_path);
        let entries = self.fs.remove_tree(&trash_path);
        self.fs.insert_tree(entries, &trash_path, &original);
        inner.tickets.remove(idx);
        Ok(())
    }

    fn purge(&self, ticket: &TrashTicket) -> PortResult<u64> {
        let mut inner = self.inner.lock().unwrap();
        let idx = inner
            .tickets
            .iter()
            .position(|t| t.trash_path == ticket.trash_path)
            .ok_or_else(|| PortError::NotFound(ticket.trash_path.clone()))?;
        self.fs.remove_tree(Path::new(&ticket.trash_path));
        let t = inner.tickets.remove(idx);
        inner.purged.push(t);
        Ok(ticket.bytes_reclaimable)
    }
}
