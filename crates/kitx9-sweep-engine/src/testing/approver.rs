use std::sync::Mutex;

use kitx9_sweep_core::{Approval, ApprovedBy, Plan, Timestamp};

use crate::ports::{ApprovalDecision, Approver, PortResult};

/// Approves as a given channel, or denies. Counts requests.
#[derive(Debug)]
pub struct FakeApprover {
    by: Option<ApprovedBy>,
    ttl_hours: i64,
    requests: Mutex<u32>,
}

impl FakeApprover {
    pub fn approving(by: ApprovedBy) -> Self {
        Self {
            by: Some(by),
            ttl_hours: 24,
            requests: Mutex::new(0),
        }
    }

    pub fn denying() -> Self {
        Self {
            by: None,
            ttl_hours: 24,
            requests: Mutex::new(0),
        }
    }

    pub fn requests(&self) -> u32 {
        *self.requests.lock().unwrap()
    }
}

impl Approver for FakeApprover {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        *self.requests.lock().unwrap() += 1;
        Ok(match &self.by {
            Some(by) => ApprovalDecision::Approved(Approval::new(
                plan.plan_hash.clone(),
                by.clone(),
                now,
                now.plus_hours(self.ttl_hours),
            )),
            None => ApprovalDecision::Denied,
        })
    }
}
