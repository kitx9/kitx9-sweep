//! `apply`: execute an approved plan.

use kit9_sweep_core::{ApplyReport, PlanHash};

use crate::{Engine, EngineError};

impl Engine {
    /// Applies the stored plan `hash`.
    ///
    /// Returns [`EngineError::ApprovalRequired`] (exit 75) when no valid
    /// approval covers the hash. For each item: re-verify identity, links,
    /// holders and the protected list; write the audit record first; then
    /// trash or run the native command. A run with skipped items reports
    /// status `partial` (exit 3).
    pub fn apply(&self, hash: &PlanHash) -> Result<ApplyReport, EngineError> {
        let _ = hash;
        Err(EngineError::NotImplemented("apply"))
    }
}
