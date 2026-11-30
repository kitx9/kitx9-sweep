//! `undo`: restore what a run moved to the trash.

use kit9_sweep_core::{Run, RunId};

use crate::{Engine, EngineError};

impl Engine {
    /// Restores every trashed entry of `run_id` that is still in the trash.
    /// Native commands cannot be undone and are reported as such.
    pub fn undo(&self, run_id: &RunId) -> Result<Run, EngineError> {
        let _ = run_id;
        Err(EngineError::NotImplemented("undo"))
    }
}
