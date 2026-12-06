use std::path::Path;

use kitx9_sweep_core::{Timestamp, TrashTicket};

use super::PortResult;

/// The OS trash: `~/.Trash` on macOS, the Recycle Bin on Windows, the
/// freedesktop trash on Linux.
///
/// # Contract
///
/// * `move_to_trash` never follows links: a link is trashed as the link.
/// * `move_to_trash` records in [`TrashTicket::identity`] the identity of
///   the object at `trash_path` right after the move, read without following
///   links the same way [`super::FileSystem::symlink_metadata`] reads it, or
///   `None` when it cannot be read.
/// * `purge` deletes only what a ticket names, i.e. only items this tool put
///   in the trash. It never empties the user's whole trash.
/// * `restore` and `purge` act on `trash_path` as it is. The engine checks
///   the ticket identity against it first; adapters do not repeat that.
pub trait Trash: Send + Sync {
    fn move_to_trash(
        &self,
        path: &Path,
        now: Timestamp,
        bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket>;

    /// Restores a trashed item to its original path. Fails if the original
    /// path is occupied again.
    fn restore(&self, ticket: &TrashTicket) -> PortResult<()>;

    /// Permanently deletes a trashed item and returns the bytes freed.
    fn purge(&self, ticket: &TrashTicket) -> PortResult<u64>;
}
