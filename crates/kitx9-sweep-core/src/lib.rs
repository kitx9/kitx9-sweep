//! Domain model and JSON output types for kitx9-sweep.
//!
//! This crate performs no I/O. Every type that crosses a process boundary
//! (CLI `--json`, MCP, the desktop app, files in the state directory) is
//! defined here with `serde` and `schemars`, so the JSON schema is generated
//! from one source.

pub mod approval;
pub mod audit;
pub mod canonical;
pub mod category;
pub mod display;
pub mod error;
pub mod exit;
pub mod i18n;
pub mod item;
pub mod os;
pub mod output;
pub mod plan;
pub mod policy;
pub mod risk;
pub mod rule;
pub mod run;
pub mod schema;
pub mod settings;
pub mod time;

pub use approval::{Approval, ApprovalMethod, ApprovedBy, PendingApproval};
pub use category::Category;
pub use error::ErrorCode;
pub use exit::ExitCode;
pub use i18n::Lang;
pub use item::{Bytes, FileIdentity, HeldBy, Item, ItemId, ScanRecord};
pub use os::Os;
pub use plan::{Plan, PlanAction, PlanHash, PlanItem, Totals};
pub use policy::{
    HumanSurface, Policy, PolicyGap, PolicyGapView, PolicyHash, PolicySettings, PolicyState,
};
pub use risk::Risk;
pub use rule::RuleId;
pub use run::{
    ApplyReport, Run, RunEntry, RunId, RunOutcome, RunStatus, TicketSkipReason, TicketState,
    TrashTicket,
};
pub use settings::{SettingsError, UserSettings};
pub use time::Timestamp;

/// Baseline version of the JSON documents that never changed shape (`status`,
/// `doctor`, `approval`, the generated references). See [`schema_version`].
pub const SCHEMA_VERSION: u32 = 1;

/// Version of the `run` document. Version 2 added the file identity and the
/// per-entry state to trash tickets; version 3 made every enum value
/// snake_case; version 4 records who approved the run (`approved_by`, with
/// `policy_hash` and `auto` when the auto-approve policy did); version 5
/// adds `approval_method` (`gui_confirm`, ADR 0011).
pub const RUN_SCHEMA_VERSION: u32 = 5;

/// Version of the `plan` document. Version 2 made every enum value
/// snake_case; version 3 rejects unknown fields in the plan, its plan items
/// and their items, and plans are checked against the rules (actions and
/// totals) before they are approved or applied.
pub const PLAN_SCHEMA_VERSION: u32 = 3;

/// Version of one top-level document kind. Version 2 made every code and
/// enum value snake_case (`user_data`, `native_command`, `in_trash`) and
/// renamed the error code `approval_required` to `pending_approval`.
/// Version 3 of `plan` and `scan-record` rejects unknown fields in items;
/// version 3 of `error` added the codes `plan_already_applied` and
/// `purge_needs_tty`; version 4 added `run_unreadable` and
/// `plan_apply_in_progress`. Version 2 of `runs` and `purge` added the list of
/// run files that could not be read (`skipped`, `skipped_runs`). Version 3
/// of `item` added `plannable` and `exclusion`, so `scan`, `plan-view` and
/// `explain`, which embed items, moved to 3 too. The auto-approve policy
/// (ADR 0010) added `policy@1` and `policy-status@1`, the error codes
/// `invalid_policy` and `policy_needs_approval` (`error@5`), the policy
/// events and `policy_hash` in `audit@3`, the `auto_approve` state in
/// `status@2` and the `auto_approve` check in `doctor@2`. `pending@1` only
/// gained the `policy_gaps` list and keeps its version. In-app confirmation
/// (ADR 0011) added the approval `method` (`approval@2`, `audit@4`) and
/// `approval_method` in run listings (`runs@3`, `run-detail@2`). Plain
/// language titles added `title` and `consequence` to `item@4` (so `scan`,
/// `plan-view` and `explain` moved to 4) and the `groups` list to `scan@4`.
/// Version 5 of `item` added `needs_terminal`, so `scan`, `plan-view` and
/// `explain` moved to 5. User settings (project roots and exclusions)
/// added `settings@1`. Version 6 of `error` added `cancelled`.
pub fn schema_version(kind: &str) -> u32 {
    match kind {
        "run" => RUN_SCHEMA_VERSION,
        "plan" => PLAN_SCHEMA_VERSION,
        "error" => 6,
        "audit" => 4,
        "item" | "scan" | "plan-view" | "explain" => 5,
        "scan-record" | "runs" => 3,
        "purge" | "apply" | "status" | "doctor" | "approval" | "run-detail" => 2,
        _ => SCHEMA_VERSION,
    }
}

/// Builds the `schema` tag for a top-level JSON document kind.
pub fn schema_tag(kind: &str) -> String {
    schema_tag_version(kind, schema_version(kind))
}

/// Builds the `schema` tag for a document kind versioned on its own.
pub fn schema_tag_version(kind: &str, version: u32) -> String {
    format!("kitx9-sweep/{kind}@{version}")
}
