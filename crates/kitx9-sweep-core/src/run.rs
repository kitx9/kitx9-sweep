//! Runs: the record of applying one plan, used for `runs`, `undo` and `purge`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{
    ApprovalMethod, ApprovedBy, FileIdentity, ItemId, PlanHash, PolicyHash, RUN_SCHEMA_VERSION,
    Timestamp, schema_tag, schema_tag_version,
};

/// Run id: unique per apply, sortable by start time. The form is
/// `run-<unix ms>-<suffix>`; the suffix keeps two applies started in the same
/// millisecond apart.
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
///
/// `identity` is read at `trash_path` right after the move. Undo and purge
/// act only when the object at `trash_path` still has this identity: trash
/// names are reused, so the name alone may now belong to something the user
/// trashed later. A ticket without an identity is never acted on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct TrashTicket {
    pub original_path: String,
    pub trash_path: String,
    pub trashed_at: Timestamp,
    pub bytes_reclaimable: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<FileIdentity>,
    /// What undo and purge have done with this ticket since.
    #[serde(default)]
    pub state: TicketState,
}

impl TrashTicket {
    /// A ticket for an item just moved to the trash, with no identity yet
    /// and state [`TicketState::InTrash`].
    pub fn new(
        original_path: impl Into<String>,
        trash_path: impl Into<String>,
        trashed_at: Timestamp,
        bytes_reclaimable: u64,
    ) -> Self {
        Self {
            original_path: original_path.into(),
            trash_path: trash_path.into(),
            trashed_at,
            bytes_reclaimable,
            identity: None,
            state: TicketState::InTrash,
        }
    }

    /// Whether undo or purge may still act on this ticket. Restored, purged,
    /// gone and skipped tickets are final.
    pub fn is_in_trash(&self) -> bool {
        matches!(self.state, TicketState::InTrash)
    }
}

/// Lifecycle of a trash ticket after `apply`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TicketState {
    /// Still in the trash, as far as this tool knows.
    #[default]
    #[serde(alias = "in-trash")]
    InTrash,
    /// Moved back to `original_path` by `undo`.
    Restored { at: Timestamp },
    /// Deleted for good by `purge`.
    Purged { at: Timestamp, freed_bytes: u64 },
    /// Nothing was at `trash_path` any more (the user emptied the trash or
    /// restored it by hand).
    Gone { at: Timestamp },
    /// Something else is at `trash_path`, or the ticket has no identity:
    /// never restored or purged.
    Skipped {
        at: Timestamp,
        reason: TicketSkipReason,
    },
}

/// Why undo or purge left a trashed entry alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TicketSkipReason {
    /// The object at `trash_path` is not the one that was trashed (the name
    /// was reused, or the item was replaced or changed).
    #[serde(alias = "identity-mismatch")]
    IdentityMismatch,
    /// The ticket records no identity (written before identities were
    /// recorded, or unreadable at trash time).
    #[serde(alias = "identity-unknown")]
    IdentityUnknown,
    /// The identity at `trash_path` could not be read now. Not final: the
    /// entry stays in the trash and is tried again next time.
    #[serde(alias = "identity-unreadable")]
    IdentityUnreadable,
}

impl TicketSkipReason {
    /// Message key of the human wording.
    pub const fn message_key(self) -> &'static str {
        match self {
            TicketSkipReason::IdentityMismatch => "ticket_skip.identity_mismatch",
            TicketSkipReason::IdentityUnknown => "ticket_skip.identity_unknown",
            TicketSkipReason::IdentityUnreadable => "ticket_skip.identity_unreadable",
        }
    }
}

/// Why an item was skipped at apply time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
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

impl SkipReason {
    /// Message key of the human wording.
    pub const fn message_key(&self) -> &'static str {
        match self {
            SkipReason::Missing => "apply.reason.missing",
            SkipReason::Changed => "apply.reason.changed",
            SkipReason::Held => "apply.reason.held",
            SkipReason::Protected => "apply.reason.protected",
            SkipReason::Link => "apply.reason.link",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum RunOutcome {
    Trashed {
        ticket: TrashTicket,
    },
    #[serde(alias = "native-command-ran")]
    NativeCommandRan {
        exit_status: i32,
    },
    Skipped {
        reason: SkipReason,
    },
    Failed {
        code: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunEntry {
    pub item_id: ItemId,
    pub path: String,
    #[serde(flatten)]
    pub outcome: RunOutcome,
}

impl RunStatus {
    /// Message key of the human wording.
    pub const fn label_key(self) -> &'static str {
        match self {
            RunStatus::Completed => "run_status.completed",
            RunStatus::Partial => "run_status.partial",
            RunStatus::Failed => "run_status.failed",
            RunStatus::Undone => "run_status.undone",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Completed,
    /// Some items were skipped or failed (exit code 3).
    Partial,
    /// The apply stopped early. A run is saved as failed before its first
    /// item and gets its real status when it finishes, so an apply that was
    /// killed leaves a failed run whose trashed entries undo and purge can
    /// still use.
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
    /// Who let the run happen: a human surface, or `policy`. Absent in runs
    /// written before `run@4`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<ApprovedBy>,
    /// The auto-approve policy that covered the plan, when `approved_by` is
    /// `policy`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_hash: Option<PolicyHash>,
    /// Whether the run started without a human approving this plan.
    #[serde(default)]
    pub auto: bool,
    /// How the human approved, when not by a typed code: `gui_confirm` for
    /// the in-app confirmation of a plan built in the desktop app (ADR 0011).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_method: Option<ApprovalMethod>,
}

impl Run {
    pub fn new(id: RunId, plan_hash: PlanHash, started_at: Timestamp) -> Self {
        Self {
            schema: schema_tag_version("run", RUN_SCHEMA_VERSION),
            id,
            plan_hash,
            started_at,
            finished_at: None,
            status: RunStatus::Completed,
            entries: vec![],
            approved_by: None,
            policy_hash: None,
            auto: false,
            approval_method: None,
        }
    }

    /// Bytes of this run still in the trash: trashed entries that were not
    /// restored, purged, found gone or skipped since.
    pub fn pending_trash(&self) -> u64 {
        self.entries
            .iter()
            .filter_map(|e| match &e.outcome {
                RunOutcome::Trashed { ticket } if ticket.is_in_trash() => {
                    Some(ticket.bytes_reclaimable)
                }
                _ => None,
            })
            .sum()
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
        let pending_trash = run.pending_trash();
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

#[cfg(test)]
mod tests {
    use super::*;

    /// History reads run files written by earlier versions.
    #[test]
    fn a_run_written_before_the_approval_method_still_loads() {
        let old = serde_json::json!({
            "schema": "kitx9-sweep/run@4",
            "id": "run-1",
            "plan_hash": "a".repeat(64),
            "started_at": 0,
            "status": "completed",
            "entries": [],
            "approved_by": "gui",
            "auto": false,
        });
        let run: Run = serde_json::from_value(old).unwrap();
        assert_eq!(run.approved_by, Some(ApprovedBy::Gui));
        assert_eq!(run.approval_method, None);
    }
}
