//! `scan`: read-only discovery of cleanable items.

use std::path::PathBuf;

use kit9_sweep_core::Item;

use crate::{Engine, EngineError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScanScope {
    /// Global caches only.
    #[default]
    Global,
    /// Build output under `roots` only.
    Projects,
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanRequest {
    pub scope: ScanScope,
    /// Project roots for the `projects` scope.
    pub roots: Vec<PathBuf>,
}

impl Engine {
    /// Scans without modifying anything. Protected paths never become items;
    /// held directories are reported with `held_by` and not selected.
    pub fn scan(&self, request: &ScanRequest) -> Result<Vec<Item>, EngineError> {
        let _ = request;
        Err(EngineError::NotImplemented("scan"))
    }
}
