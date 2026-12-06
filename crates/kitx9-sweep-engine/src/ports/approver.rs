use kitx9_sweep_core::{Approval, Plan, Policy, PolicyHash, Timestamp};

use super::{PortError, PortResult};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approved(Approval),
    Denied,
}

/// A human's answer to turning on or widening the auto-approve policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyDecision {
    /// The human typed the code of the policy with this hash.
    Approved(PolicyHash),
    Denied,
}

/// Interactive approval by a human. Implementations: the TTY prompt with a
/// confirmation code (CLI), the TUI, the desktop app, and optional
/// biometrics (Touch ID, Windows Hello).
///
/// Agent surfaces are never given an `Approver`.
pub trait Approver: Send + Sync {
    /// Shows the plan and asks for approval.
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision>;

    /// Shows the proposed auto-approve `policy` (and the `current` one, if
    /// any) and asks the human to type its code: the first four hex
    /// characters of a hash over its settings, [`Policy::confirmation_code`],
    /// checked with [`Policy::matches_code`]. It does not change with
    /// `created_at`, so every surface shows the same code for the same
    /// settings. Only called for a change that turns
    /// auto-approve on or widens it. Surfaces that do not offer this keep
    /// the default, which refuses.
    fn request_policy(
        &self,
        policy: &Policy,
        current: Option<&Policy>,
        now: Timestamp,
    ) -> PortResult<PolicyDecision> {
        let _ = (policy, current, now);
        Err(PortError::Unsupported("policy approval on this surface"))
    }
}
