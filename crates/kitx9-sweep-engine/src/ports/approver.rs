use kitx9_sweep_core::{Approval, Plan, Timestamp};

use super::PortResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApprovalDecision {
    Approved(Approval),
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
}
