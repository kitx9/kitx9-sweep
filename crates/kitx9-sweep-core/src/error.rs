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
    ApprovalRequired,
    ApprovalNeedsTty,
    ApprovalDenied,
    AuditUnavailable,
    PermissionDenied,
    PartialRun,
    NotFound,
    Internal,
}

impl ErrorCode {
    pub const ALL: [ErrorCode; 14] = [
        ErrorCode::NotImplemented,
        ErrorCode::InvalidArguments,
        ErrorCode::InvalidPlan,
        ErrorCode::EmptySelection,
        ErrorCode::PlanExpired,
        ErrorCode::PlanHashMismatch,
        ErrorCode::ApprovalRequired,
        ErrorCode::ApprovalNeedsTty,
        ErrorCode::ApprovalDenied,
        ErrorCode::AuditUnavailable,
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
            ErrorCode::ApprovalRequired => ExitCode::ApprovalPending,
            ErrorCode::PermissionDenied => ExitCode::NoPermission,
            ErrorCode::PartialRun => ExitCode::Partial,
            _ => ExitCode::Error,
        }
    }
}
