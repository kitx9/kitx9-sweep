//! Runs: the record of applying one plan, used for `runs`, `undo` and `purge`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{ItemId, PlanHash, Timestamp, schema_tag};

/// Run id: unique per apply, sortable by start time.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct RunId(pub String);

impl std::fmt::Display for RunId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// Where a trashed item went, so it can be restored or purged. Purge only
/// ever touches locations recorded in a ticket.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrashTicket {
    pub original_path: String,
    pub trash_path: String,
    pub trashed_at: Timestamp,
    pub bytes_reclaimable: u64,
}

/// Why an item was skipped at apply time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SkipReason {
    /// Path no longer exists.
    Missing,
    /// Inode, mtime or size differ from the plan.
    Changed,
    /// A running process holds files under it.
    Held,
    /// Matches the protected list.
    Protected,
    /// The path is or became a symlink, junction or reparse point.
    Link,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
pub enum RunOutcome {
    Trashed { ticket: TrashTicket },
    NativeCommandRan { exit_status: i32 },
    Skipped { reason: SkipReason },
    Failed { code: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunEntry {
    pub item_id: ItemId,
    pub path: String,
    #[serde(flatten)]
    pub outcome: RunOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RunStatus {
    Completed,
    /// Some items were skipped or failed (exit code 3).
    Partial,
    Failed,
    Undone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Run {
    pub schema: String,
    pub id: RunId,
    pub plan_hash: PlanHash,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    pub status: RunStatus,
    pub entries: Vec<RunEntry>,
}

impl Run {
    pub fn new(id: RunId, plan_hash: PlanHash, started_at: Timestamp) -> Self {
        Self {
            schema: schema_tag("run"),
            id,
            plan_hash,
            started_at,
            finished_at: None,
            status: RunStatus::Completed,
            entries: vec![],
        }
    }
}

/// Result of `apply`. Moving to the trash frees nothing yet, so the report
/// separates bytes freed now (native commands) from bytes pending in the
/// trash until `purge`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ApplyReport {
    pub schema: String,
    pub run_id: RunId,
    pub status: RunStatus,
    pub freed_now: u64,
    pub pending_trash: u64,
    pub skipped: Vec<RunEntry>,
}

impl ApplyReport {
    /// Builds the report from a finished run.
    pub fn from_run(run: &Run, freed_now: u64) -> Self {
        let pending_trash = run
            .entries
            .iter()
            .filter_map(|e| match &e.outcome {
                RunOutcome::Trashed { ticket } => Some(ticket.bytes_reclaimable),
                _ => None,
            })
            .sum();
        Self {
            schema: schema_tag("apply"),
            run_id: run.id.clone(),
            status: run.status,
            freed_now,
            pending_trash,
            skipped: run
                .entries
                .iter()
                .filter(|e| {
                    matches!(
                        e.outcome,
                        RunOutcome::Skipped { .. } | RunOutcome::Failed { .. }
                    )
                })
                .cloned()
                .collect(),
        }
    }
}
