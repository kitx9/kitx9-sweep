use kitx9_sweep_core::{Plan, Timestamp};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortError, PortResult};

/// Touch ID approval (LocalAuthentication). Optional and off by default;
/// needs a signed app, so it arrives with the desktop app.
#[derive(Debug, Clone, Copy, Default)]
pub struct TouchIdApprover;

impl Approver for TouchIdApprover {
    fn request(&self, _plan: &Plan, _now: Timestamp) -> PortResult<ApprovalDecision> {
        Err(PortError::NotImplemented("macos Touch ID approver"))
    }
}

pub fn biometric() -> Option<Box<dyn Approver>> {
    Some(Box::new(TouchIdApprover))
}
