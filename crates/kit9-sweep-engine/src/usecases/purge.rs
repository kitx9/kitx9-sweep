//! `purge`: permanently delete what this tool moved to the trash.

use crate::{Engine, EngineError};

/// Default time trashed items are kept before `purge` deletes them.
pub const DEFAULT_RETENTION_HOURS: i64 = 72;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeRequest {
    pub retention_hours: i64,
    /// `--purge-now`: ignore retention. Humans only (TTY required); agent
    /// and policy surfaces never set it.
    pub now: bool,
}

impl Default for PurgeRequest {
    fn default() -> Self {
        Self {
            retention_hours: DEFAULT_RETENTION_HOURS,
            now: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeReport {
    pub purged_items: u64,
    pub freed_bytes: u64,
}

impl Engine {
    /// Deletes only trash tickets recorded in runs, older than retention.
    /// Never empties the user's whole trash.
    pub fn purge(&self, request: &PurgeRequest) -> Result<PurgeReport, EngineError> {
        let _ = request;
        Err(EngineError::NotImplemented("purge"))
    }
}
