use kitx9_sweep_core::output::ErrorView;
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang, PendingApproval, PlanHash, RunId};

use crate::PortError;

/// Errors returned by use cases. Each maps to a stable [`ErrorCode`] and,
/// through it, to an [`ExitCode`].
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("`{0}` is not implemented yet")]
    NotImplemented(&'static str),
    #[error("invalid plan: {0}")]
    InvalidPlan(String),
    #[error("plan has expired")]
    PlanExpired,
    #[error("plan content does not match its hash")]
    PlanHashMismatch,
    #[error("plan {0} is waiting for approval")]
    PendingApproval(PlanHash),
    #[error("approval requires an interactive terminal")]
    ApprovalNeedsTty,
    #[error("the plan was not approved")]
    ApprovalDenied,
    /// The plan already has a run that used its approval up.
    #[error("plan was already applied in run {0}")]
    PlanAlreadyApplied(RunId),
    /// A run file cannot be read, so whether the plan was applied is unknown:
    /// apply and approve refuse rather than assume it was not.
    #[error("run file cannot be read: {0}")]
    RunUnreadable(String),
    /// Another apply of the same plan holds its lock.
    #[error("another apply of plan {0} is running")]
    PlanApplyInProgress(PlanHash),
    /// An immediate purge was asked for without an interactive terminal.
    #[error("purging before the default retention requires an interactive terminal")]
    PurgeNeedsTty,
    #[error("audit log unavailable: {0}")]
    AuditUnavailable(String),
    #[error("rules: {0}")]
    Rules(#[from] kitx9_sweep_rules::RulesError),
    #[error(transparent)]
    Port(#[from] PortError),
}

impl EngineError {
    pub fn code(&self) -> ErrorCode {
        match self {
            EngineError::NotImplemented(_) => ErrorCode::NotImplemented,
            EngineError::InvalidPlan(_) => ErrorCode::InvalidPlan,
            EngineError::PlanExpired => ErrorCode::PlanExpired,
            EngineError::PlanHashMismatch => ErrorCode::PlanHashMismatch,
            EngineError::PendingApproval(_) => ErrorCode::PendingApproval,
            EngineError::ApprovalNeedsTty => ErrorCode::ApprovalNeedsTty,
            EngineError::ApprovalDenied => ErrorCode::ApprovalDenied,
            EngineError::PlanAlreadyApplied(_) => ErrorCode::PlanAlreadyApplied,
            EngineError::RunUnreadable(_) => ErrorCode::RunUnreadable,
            EngineError::PlanApplyInProgress(_) => ErrorCode::PlanApplyInProgress,
            EngineError::PurgeNeedsTty => ErrorCode::PurgeNeedsTty,
            EngineError::AuditUnavailable(_) => ErrorCode::AuditUnavailable,
            EngineError::Rules(_) => ErrorCode::Internal,
            EngineError::Port(PortError::PermissionDenied(_)) => ErrorCode::PermissionDenied,
            EngineError::Port(PortError::NotFound(_)) => ErrorCode::NotFound,
            EngineError::Port(PortError::NotImplemented(_)) => ErrorCode::NotImplemented,
            EngineError::Port(_) => ErrorCode::Internal,
        }
    }

    pub fn exit_code(&self) -> ExitCode {
        self.code().exit_code()
    }

    /// Placeholder values for the localized message of [`Self::code`]:
    /// `command`, `detail`, and the values some messages name (`run_id`,
    /// `hours`). Every surface renders engine errors with these.
    pub fn message_args(&self) -> Vec<(&'static str, String)> {
        let command = match self {
            EngineError::NotImplemented(name) => (*name).to_owned(),
            _ => String::new(),
        };
        let mut args = vec![("command", command), ("detail", self.to_string())];
        match self {
            EngineError::PlanAlreadyApplied(run_id) => args.push(("run_id", run_id.0.clone())),
            EngineError::RunUnreadable(file) => args.push(("file", file.clone())),
            EngineError::PurgeNeedsTty => args.push((
                "hours",
                crate::usecases::purge::DEFAULT_RETENTION_HOURS.to_string(),
            )),
            _ => {}
        }
        args
    }

    /// The `error@3` document for this error: the one mapping from engine
    /// errors to JSON, used by the CLI, the TUI and the desktop app.
    pub fn view(&self, lang: Lang) -> ErrorView {
        let args = self.message_args();
        let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
        ErrorView::new(lang, self.code(), &args)
    }
}

impl From<PendingApproval> for EngineError {
    fn from(p: PendingApproval) -> Self {
        EngineError::PendingApproval(p.plan_hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_exit_codes() {
        assert_eq!(EngineError::NotImplemented("scan").exit_code().code(), 1);
        assert_eq!(
            EngineError::PendingApproval(PlanHash("a".into()))
                .exit_code()
                .code(),
            75
        );
        assert_eq!(
            EngineError::Port(PortError::PermissionDenied("/x".into()))
                .exit_code()
                .code(),
            77
        );
    }

    #[test]
    fn new_codes_and_message_args() {
        let used = EngineError::PlanAlreadyApplied(RunId("run-1-0".into()));
        assert_eq!(used.code(), ErrorCode::PlanAlreadyApplied);
        assert_eq!(used.exit_code().code(), 1);
        assert!(
            used.message_args()
                .contains(&("run_id", "run-1-0".to_owned()))
        );
        let tty = EngineError::PurgeNeedsTty;
        assert_eq!(tty.code().code(), "purge_needs_tty");
        assert!(tty.message_args().contains(&("hours", "72".to_owned())));
    }
}
