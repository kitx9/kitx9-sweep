use kitx9_sweep_core::{Plan, Timestamp};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortError, PortResult};

/// Windows Hello approval. Optional and off by default.
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowsHelloApprover;

impl Approver for WindowsHelloApprover {
    fn request(&self, _plan: &Plan, _now: Timestamp) -> PortResult<ApprovalDecision> {
        Err(PortError::NotImplemented("windows Windows Hello approver"))
    }
}

pub fn biometric() -> Option<Box<dyn Approver>> {
    Some(Box::new(WindowsHelloApprover))
}
