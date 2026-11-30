use std::path::Path;

use kit9_sweep_core::{Timestamp, TrashTicket};
use kit9_sweep_engine::ports::{PortError, PortResult, Trash};

/// `~/.Trash` via the system file manager API (keeps "Put Back" working).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeTrash;

impl Trash for NativeTrash {
    fn move_to_trash(
        &self,
        _path: &Path,
        _now: Timestamp,
        _bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket> {
        Err(PortError::NotImplemented("macos Trash::move_to_trash"))
    }

    fn restore(&self, _ticket: &TrashTicket) -> PortResult<()> {
        Err(PortError::NotImplemented("macos Trash::restore"))
    }

    fn purge(&self, _ticket: &TrashTicket) -> PortResult<u64> {
        Err(PortError::NotImplemented("macos Trash::purge"))
    }
}
