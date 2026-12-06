//! Audit records. The engine writes a record before every destructive step
//! and refuses to act when the write fails.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ApprovedBy, PlanHash, RunId, RunOutcome, Timestamp};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum AuditEvent {
    PlanApproved {
        plan_hash: PlanHash,
        by: ApprovedBy,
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
    PolicyApproved {
        policy_hash: String,
    },
}

/// One line of `audit.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AuditRecord {
    pub at: Timestamp,
    #[serde(flatten)]
    pub event: AuditEvent,
}
