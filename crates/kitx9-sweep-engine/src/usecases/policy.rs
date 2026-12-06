//! `policy`: unattended cleaning within limits a human approved once.
//!
//! A policy file is approved by its hash. Editing it changes the hash, and
//! the next `policy run` returns exit 75 until a human approves again.
//! Policies never act on `user_data` or `protected` items, and act on
//! `redownload` only with `allow_redownload`.

use kitx9_sweep_core::{ApplyReport, Approval};

use crate::ports::{Approver, ScheduleSpec};
use crate::{Engine, EngineError};

impl Engine {
    /// Parses and validates a policy file; returns its hash.
    pub fn policy_check(&self, source: &str) -> Result<String, EngineError> {
        let _ = source;
        Err(EngineError::NotImplemented("policy check"))
    }

    pub fn policy_approve(
        &self,
        source: &str,
        approver: &dyn Approver,
    ) -> Result<Approval, EngineError> {
        let _ = (source, approver);
        Err(EngineError::NotImplemented("policy approve"))
    }

    /// Scans, plans within the policy and applies with approval
    /// `policy:<hash>`.
    pub fn policy_run(&self, source: &str) -> Result<ApplyReport, EngineError> {
        let _ = source;
        Err(EngineError::NotImplemented("policy run"))
    }

    pub fn policy_install(&self, spec: &ScheduleSpec) -> Result<(), EngineError> {
        let _ = spec;
        Err(EngineError::NotImplemented("policy install"))
    }

    pub fn policy_uninstall(&self) -> Result<(), EngineError> {
        Err(EngineError::NotImplemented("policy uninstall"))
    }
}
