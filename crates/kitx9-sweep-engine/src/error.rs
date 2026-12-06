use kitx9_sweep_core::{ErrorCode, ExitCode, PendingApproval, PlanHash};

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
    ApprovalRequired(PlanHash),
    #[error("approval requires an interactive terminal")]
    ApprovalNeedsTty,
    #[error("the plan was not approved")]
    ApprovalDenied,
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
            EngineError::ApprovalRequired(_) => ErrorCode::ApprovalRequired,
            EngineError::ApprovalNeedsTty => ErrorCode::ApprovalNeedsTty,
            EngineError::ApprovalDenied => ErrorCode::ApprovalDenied,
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
}

impl From<PendingApproval> for EngineError {
    fn from(p: PendingApproval) -> Self {
        EngineError::ApprovalRequired(p.plan_hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_exit_codes() {
        assert_eq!(EngineError::NotImplemented("scan").exit_code().code(), 1);
        assert_eq!(
            EngineError::ApprovalRequired(PlanHash("a".into()))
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
}
