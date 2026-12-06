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
pub mod error;
pub mod exit;
pub mod i18n;
pub mod item;
pub mod os;
pub mod output;
pub mod plan;
pub mod risk;
pub mod rule;
pub mod run;
pub mod schema;
pub mod time;

pub use approval::{Approval, ApprovedBy, PendingApproval};
pub use category::Category;
pub use error::ErrorCode;
pub use exit::ExitCode;
pub use i18n::Lang;
pub use item::{Bytes, FileIdentity, HeldBy, Item, ItemId, ScanRecord};
pub use os::Os;
pub use plan::{Plan, PlanAction, PlanHash, PlanItem, Totals};
pub use risk::Risk;
pub use rule::RuleId;
pub use run::{
    ApplyReport, Run, RunEntry, RunId, RunOutcome, RunStatus, TicketSkipReason, TicketState,
    TrashTicket,
};
pub use time::Timestamp;

/// Version of the JSON schemas emitted by this build. Every top-level JSON
/// document carries a `schema` field of the form `kitx9-sweep/<kind>@<version>`.
pub const SCHEMA_VERSION: u32 = 1;

/// Version of the `run` document. Version 2 added the file identity and the
/// per-entry state to trash tickets.
pub const RUN_SCHEMA_VERSION: u32 = 2;

/// Builds the `schema` tag for a top-level JSON document kind.
pub fn schema_tag(kind: &str) -> String {
    schema_tag_version(kind, SCHEMA_VERSION)
}

/// Builds the `schema` tag for a document kind versioned on its own.
pub fn schema_tag_version(kind: &str, version: u32) -> String {
    format!("kitx9-sweep/{kind}@{version}")
}
