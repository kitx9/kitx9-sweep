use kitx9_sweep_core::i18n::{self, Lang};
use kitx9_sweep_core::output::ErrorView;
use kitx9_sweep_core::{ErrorCode, ExitCode, ItemId, PendingApproval, PlanHash, PolicyGap, RunId};

use crate::PortError;
use crate::usecases::plan::Exclusion;

/// Why a human selection of scan items cannot become a plan as it stands.
/// A selection is planned whole or not at all: the engine never drops a
/// ticked item silently.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SelectionError {
    #[error("no items were selected")]
    Empty,
    #[error("there is no stored scan; run a scan first")]
    NoScan,
    /// Ids not in the latest scan, and ids the engine will not plan, each
    /// with the first reason.
    #[error("{}", english_rejection(.unknown, .refused))]
    Rejected {
        unknown: Vec<ItemId>,
        refused: Vec<(ItemId, Exclusion)>,
    },
}

fn english_rejection(unknown: &[ItemId], refused: &[(ItemId, Exclusion)]) -> String {
    let mut parts = Vec::new();
    if !unknown.is_empty() {
        parts.push(format!("not in the latest scan: {}", join_ids(unknown)));
    }
    if !refused.is_empty() {
        let list: Vec<String> = refused
            .iter()
            .map(|(id, why)| format!("{} ({})", id.0, why.code()))
            .collect();
        parts.push(format!("will not be planned: {}", list.join(", ")));
    }
    parts.join("; ")
}

fn join_ids(ids: &[ItemId]) -> String {
    ids.iter()
        .map(|i| i.0.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

impl SelectionError {
    /// The localized detail of this error, naming every id it refuses.
    pub fn detail(&self, lang: Lang) -> String {
        match self {
            SelectionError::Empty => i18n::text(lang, "plan.selection_empty"),
            SelectionError::NoScan => i18n::text(lang, "plan.no_scan"),
            SelectionError::Rejected { unknown, refused } => {
                let mut parts = Vec::new();
                if !unknown.is_empty() {
                    parts.push(i18n::format(
                        lang,
                        "plan.selection_unknown",
                        &[("ids", &join_ids(unknown))],
                    ));
                }
                for (id, why) in refused {
                    parts.push(i18n::format(
                        lang,
                        "plan.selection_refused",
                        &[
                            ("id", &id.0),
                            ("reason", &i18n::text(lang, why.message_key())),
                        ],
                    ));
                }
                parts.join(" ")
            }
        }
    }
}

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
    /// No approval covers the plan, and neither does the auto-approve
    /// policy, for the reasons in `policy_gaps`.
    #[error("plan {plan_hash} is waiting for approval")]
    PendingApproval {
        plan_hash: PlanHash,
        policy_gaps: Vec<PolicyGap>,
    },
    #[error("approval requires an interactive terminal")]
    ApprovalNeedsTty,
    #[error("the plan was not approved")]
    ApprovalDenied,
    /// Too many wrong confirmation codes for this plan (or for the policy)
    /// in this process.
    #[error("too many wrong confirmation codes; locked until restart")]
    ApprovalLocked,
    /// The auto-approve settings are not valid.
    #[error("{0}")]
    InvalidPolicy(String),
    /// The change turns on or widens auto-approve, so it needs a human to
    /// type the policy's code through an approver.
    /// The user settings asked for, or the stored ones, are not valid.
    #[error("invalid settings: {0}")]
    InvalidSettings(String),
    #[error("turning on or widening auto-approve needs the policy's code")]
    PolicyNeedsApproval,
    #[error("cannot plan the selection: {0}")]
    Selection(#[from] SelectionError),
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
    /// The scan was stopped, by its token or by a newer scan, and was not
    /// saved.
    #[error("the scan was stopped")]
    Cancelled,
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
            EngineError::PendingApproval { .. } => ErrorCode::PendingApproval,
            EngineError::InvalidPolicy(_) => ErrorCode::InvalidPolicy,
            EngineError::PolicyNeedsApproval => ErrorCode::PolicyNeedsApproval,
            EngineError::InvalidSettings(_) => ErrorCode::InvalidArguments,
            EngineError::ApprovalNeedsTty => ErrorCode::ApprovalNeedsTty,
            EngineError::ApprovalDenied | EngineError::ApprovalLocked => ErrorCode::ApprovalDenied,
            EngineError::Selection(SelectionError::NoScan) => ErrorCode::NotFound,
            EngineError::Selection(_) => ErrorCode::EmptySelection,
            EngineError::PlanAlreadyApplied(_) => ErrorCode::PlanAlreadyApplied,
            EngineError::RunUnreadable(_) => ErrorCode::RunUnreadable,
            EngineError::PlanApplyInProgress(_) => ErrorCode::PlanApplyInProgress,
            EngineError::PurgeNeedsTty => ErrorCode::PurgeNeedsTty,
            EngineError::Cancelled => ErrorCode::Cancelled,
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
    /// `hours`). Every surface renders engine errors with these. Selection
    /// errors get a `detail` in `lang`; other details are diagnostic text.
    pub fn message_args(&self, lang: Lang) -> Vec<(&'static str, String)> {
        let command = match self {
            EngineError::NotImplemented(name) => (*name).to_owned(),
            _ => String::new(),
        };
        let detail = match self {
            EngineError::Selection(e) => e.detail(lang),
            _ => self.to_string(),
        };
        let mut args = vec![("command", command), ("detail", detail)];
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

    /// The `pending@1` document for [`EngineError::PendingApproval`], with
    /// the policy gaps in `lang`; `None` for every other error.
    pub fn pending(&self, lang: Lang) -> Option<PendingApproval> {
        match self {
            EngineError::PendingApproval {
                plan_hash,
                policy_gaps,
            } => Some(PendingApproval::new(plan_hash.clone()).with_policy_gaps(policy_gaps, lang)),
            _ => None,
        }
    }

    /// The `error@6` document for this error: the one mapping from engine
    /// errors to JSON, used by the CLI, the TUI and the desktop app.
    pub fn view(&self, lang: Lang) -> ErrorView {
        let args = self.message_args(lang);
        let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
        ErrorView::new(lang, self.code(), &args)
    }
}

impl From<PendingApproval> for EngineError {
    fn from(p: PendingApproval) -> Self {
        EngineError::PendingApproval {
            plan_hash: p.plan_hash,
            policy_gaps: p.policy_gaps.iter().map(|g| g.code).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_to_exit_codes() {
        assert_eq!(EngineError::NotImplemented("scan").exit_code().code(), 1);
        assert_eq!(
            EngineError::PendingApproval {
                plan_hash: PlanHash("a".into()),
                policy_gaps: vec![PolicyGap::PolicyOff],
            }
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
            used.message_args(Lang::En)
                .contains(&("run_id", "run-1-0".to_owned()))
        );
        let tty = EngineError::PurgeNeedsTty;
        assert_eq!(tty.code().code(), "purge_needs_tty");
        assert!(
            tty.message_args(Lang::En)
                .contains(&("hours", "72".to_owned()))
        );
    }
}
