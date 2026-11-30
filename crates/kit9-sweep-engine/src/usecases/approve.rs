//! `approve`: record a human approval for one plan hash.

use kit9_sweep_core::{Approval, PlanHash};

use crate::ports::Approver;
use crate::{Engine, EngineError};

impl Engine {
    /// Asks `approver` to approve the stored plan `hash`, then writes the
    /// approval to the audit log and the state store.
    pub fn approve(
        &self,
        hash: &PlanHash,
        approver: &dyn Approver,
    ) -> Result<Approval, EngineError> {
        let _ = (hash, approver);
        Err(EngineError::NotImplemented("approve"))
    }
}
