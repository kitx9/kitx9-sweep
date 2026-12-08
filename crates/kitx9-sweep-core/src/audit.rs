//! Audit records. The engine writes a record before every destructive step
//! and refuses to act when the write fails.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    ApprovalMethod, ApprovedBy, HumanSurface, PlanHash, PolicyHash, RunId, RunOutcome, Timestamp,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AuditEvent {
    /// A human approved the plan, or (`by: policy`) the auto-approve policy
    /// with hash `policy_hash` covered it at apply time. A policy record is
    /// written right before the run it starts.
    PlanApproved {
        plan_hash: PlanHash,
        by: ApprovedBy,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        policy_hash: Option<PolicyHash>,
        /// `gui_confirm` when the human approved in the desktop app by the
        /// in-app confirmation (ADR 0011); absent for a typed code.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        method: Option<ApprovalMethod>,
    },
    RunStarted {
        run_id: RunId,
        plan_hash: PlanHash,
    },
    /// Written before the action on `path` is attempted.
    ActionIntent {
        run_id: RunId,
        path: String,
        action: String,
    },
    ActionResult {
        run_id: RunId,
        path: String,
        result: RunOutcome,
    },
    RunFinished {
        run_id: RunId,
    },
    Undo {
        run_id: RunId,
        path: String,
    },
    Purge {
        path: String,
        bytes: u64,
    },
    /// A human typed the code to turn on or widen the auto-approve policy;
    /// written before `policy.json` is replaced.
    PolicyApproved {
        policy_hash: PolicyHash,
        by: HumanSurface,
    },
    /// The policy was turned off or narrowed (no code needed); written
    /// before `policy.json` is replaced.
    PolicyNarrowed {
        policy_hash: PolicyHash,
        by: HumanSurface,
        enabled: bool,
    },
}

/// One line of `audit.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRecord {
    pub at: Timestamp,
    #[serde(flatten)]
    pub event: AuditEvent,
}
