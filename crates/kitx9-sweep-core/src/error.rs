//! Stable error codes for JSON output. Codes never change meaning; the
//! accompanying `message` text follows the selected language.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::ExitCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    NotImplemented,
    InvalidArguments,
    InvalidPlan,
    EmptySelection,
    PlanExpired,
    PlanHashMismatch,
    PendingApproval,
    ApprovalNeedsTty,
    ApprovalDenied,
    // The plan already has a run: its approval is used up.
    PlanAlreadyApplied,
    // A run file could not be read, so whether the plan was applied is unknown.
    RunUnreadable,
    // Another apply of the same plan holds its lock.
    PlanApplyInProgress,
    // An immediate purge (`--purge-now`, or a retention below the default)
    // was asked for without an interactive terminal.
    PurgeNeedsTty,
    // The auto-approve settings asked for are not valid (e.g. an expiry in
    // the past).
    InvalidPolicy,
    // The change turns on or widens auto-approve, which needs a human to
    // type the policy's code.
    PolicyNeedsApproval,
    AuditUnavailable,
    // A scan was stopped (by the user, or by a newer scan) and not saved.
    Cancelled,
    PermissionDenied,
    PartialRun,
    NotFound,
    Internal,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 21] = [
        ErrorCode::NotImplemented,
        ErrorCode::InvalidArguments,
        ErrorCode::InvalidPlan,
        ErrorCode::EmptySelection,
        ErrorCode::PlanExpired,
        ErrorCode::PlanHashMismatch,
        ErrorCode::PendingApproval,
        ErrorCode::ApprovalNeedsTty,
        ErrorCode::ApprovalDenied,
        ErrorCode::PlanAlreadyApplied,
        ErrorCode::RunUnreadable,
        ErrorCode::PlanApplyInProgress,
        ErrorCode::PurgeNeedsTty,
        ErrorCode::InvalidPolicy,
        ErrorCode::PolicyNeedsApproval,
        ErrorCode::AuditUnavailable,
        ErrorCode::Cancelled,
        ErrorCode::PermissionDenied,
        ErrorCode::PartialRun,
        ErrorCode::NotFound,
        ErrorCode::Internal,
    ];

    pub fn code(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Message key for the localized message.
    pub fn message_key(self) -> String {
        format!("error.{}", self.code())
    }

    pub const fn exit_code(self) -> ExitCode {
        match self {
            ErrorCode::InvalidArguments => ExitCode::Usage,
            ErrorCode::PendingApproval => ExitCode::ApprovalPending,
            ErrorCode::PermissionDenied => ExitCode::NoPermission,
            ErrorCode::PartialRun => ExitCode::Partial,
            _ => ExitCode::Error,
        }
    }
}
