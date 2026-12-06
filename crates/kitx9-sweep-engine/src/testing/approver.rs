use std::sync::Mutex;

use kitx9_sweep_core::{Approval, ApprovedBy, Plan, Policy, Timestamp};

use crate::ports::{ApprovalDecision, Approver, PolicyDecision, PortResult};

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
                *by,
                now,
                now.plus_hours(self.ttl_hours),
            )),
            None => ApprovalDecision::Denied,
        })
    }

    /// Approves the policy it is shown when approving, like a human typing
    /// the right code; denies otherwise.
    fn request_policy(
        &self,
        policy: &Policy,
        _current: Option<&Policy>,
        _now: Timestamp,
    ) -> PortResult<PolicyDecision> {
        *self.requests.lock().unwrap() += 1;
        Ok(match &self.by {
            Some(_) => PolicyDecision::Approved(policy.hash()),
            None => PolicyDecision::Denied,
        })
    }
}
