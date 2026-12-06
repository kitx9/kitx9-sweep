//! JSON output documents. Field names and codes are stable English; text
//! fields (`message`, `reason`, `cost`, labels) are rendered in the selected
//! language from message keys.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::approval::ApprovedBy;
use crate::i18n::{self, Lang};
use crate::{
    Approval, Bytes, Category, ErrorCode, HeldBy, Item, ItemId, Plan, PlanAction, PlanHash, Risk,
    RuleId, RunId, RunStatus, Timestamp, Totals, schema_tag,
};

/// `kitx9-sweep/error@1`: printed on stdout for every failed command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ErrorView {
    pub schema: String,
    pub code: ErrorCode,
    pub exit_code: u8,
    pub message: String,
}

impl ErrorView {
    /// Renders the localized message for `code`, filling `args`.
    pub fn new(lang: Lang, code: ErrorCode, args: &[(&str, &str)]) -> Self {
        Self {
            schema: schema_tag("error"),
            code,
            exit_code: code.exit_code().code(),
            message: i18n::format(lang, &code.message_key(), args),
        }
    }
}

/// `kitx9-sweep/item@1`: an item as shown to agents and humans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ItemView {
    pub schema: String,
    pub id: ItemId,
    pub path: String,
    pub category: Category,
    pub risk: Risk,
    #[serde(flatten)]
    pub bytes: Bytes,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
    pub rule: RuleId,
    pub held_by: Vec<HeldBy>,
    /// Part of the item is protected: it can never be planned.
    #[serde(default)]
    pub contains_protected: bool,
    pub selected: bool,
}

impl ItemView {
    pub fn render(item: &Item, lang: Lang) -> Self {
        Self {
            schema: schema_tag("item"),
            id: item.id.clone(),
            path: item.path.clone(),
            category: item.category,
            risk: item.risk,
            bytes: item.bytes,
            reason: i18n::text(lang, &item.reason_key),
            cost: item.cost_key.as_deref().map(|k| i18n::text(lang, k)),
            rule: item.rule.clone(),
            held_by: item.held_by.clone(),
            contains_protected: item.contains_protected,
            selected: item.selected,
        }
    }
}

/// `kitx9-sweep/scan@1`: result of a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanView {
    pub schema: String,
    pub items: Vec<ItemView>,
    pub totals: Totals,
}

impl ScanView {
    pub fn render(items: &[Item], lang: Lang) -> Self {
        Self {
            schema: schema_tag("scan"),
            items: items.iter().map(|i| ItemView::render(i, lang)).collect(),
            totals: Totals::of(items),
        }
    }
}

/// One item of a plan as shown to agents and humans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanItemView {
    #[serde(flatten)]
    pub item: ItemView,
    pub action: PlanAction,
    pub undoable: bool,
}

/// `kitx9-sweep/plan-view@1`: a plan with rendered text, the confirmation code
/// a human retypes to approve, and any shortfall against `--free`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanView {
    pub schema: String,
    pub plan_hash: PlanHash,
    pub confirmation_code: String,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub items: Vec<PlanItemView>,
    pub totals: Totals,
    /// Bytes still missing when `--free` could not be met.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shortfall_bytes: Option<u64>,
    /// Where the plan file was written, when `-o` was given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

impl PlanView {
    pub fn render(plan: &Plan, shortfall: Option<u64>, lang: Lang) -> Self {
        Self {
            schema: schema_tag("plan-view"),
            plan_hash: plan.plan_hash.clone(),
            confirmation_code: plan.plan_hash.confirmation_code(),
            created_at: plan.created_at,
            expires_at: plan.expires_at,
            items: plan
                .items
                .iter()
                .map(|p| PlanItemView {
                    item: ItemView::render(&p.item, lang),
                    action: p.action.clone(),
                    undoable: p.action.undoable(),
                })
                .collect(),
            totals: plan.totals,
            shortfall_bytes: shortfall,
            file: None,
        }
    }
}

/// Lifecycle state of a plan, as reported by `agent status`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanState {
    /// Waiting for a human approval (exit 75).
    PendingApproval,
    /// Approved and not yet applied.
    Approved,
    /// Past its expiry without being applied.
    Expired,
    /// Applied; every item ran.
    Applied,
    /// Applied, but some items were skipped or failed.
    PartlyApplied,
    /// Applied, then undone.
    Undone,
}

impl PlanState {
    /// Stable wire name, the same as the JSON value.
    pub const fn as_str(self) -> &'static str {
        match self {
            PlanState::PendingApproval => "pending_approval",
            PlanState::Approved => "approved",
            PlanState::Expired => "expired",
            PlanState::Applied => "applied",
            PlanState::PartlyApplied => "partly_applied",
            PlanState::Undone => "undone",
        }
    }

    /// Message key of the `next` text for this state.
    pub fn next_key(self) -> String {
        format!("status.next.{}", self.as_str())
    }
}

/// One plan's state: the body of `agent status` for a single plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanStatusView {
    pub schema: String,
    pub plan_hash: PlanHash,
    pub state: PlanState,
    pub expires_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<ApprovedBy>,
    /// The run that applied the plan, when it was applied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<RunId>,
    /// What the agent or the human should do next, in the selected language.
    pub next: String,
}

impl PlanStatusView {
    pub fn render(
        plan_hash: &PlanHash,
        state: PlanState,
        expires_at: Timestamp,
        approval: Option<&Approval>,
        run_id: Option<&RunId>,
        lang: Lang,
    ) -> Self {
        let hash = plan_hash.as_str();
        let run = run_id.map(|r| r.0.as_str()).unwrap_or("");
        Self {
            schema: schema_tag("status"),
            plan_hash: plan_hash.clone(),
            state,
            expires_at,
            approved_at: approval.map(|a| a.at),
            approved_by: approval.map(|a| a.by.clone()),
            run_id: run_id.cloned(),
            next: i18n::format(lang, &state.next_key(), &[("hash", hash), ("run", run)]),
        }
    }
}

/// One run in the recent-runs list of `agent status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunStatusView {
    pub run_id: RunId,
    pub plan_hash: PlanHash,
    pub started_at: Timestamp,
    pub status: RunStatus,
}

/// `agent status` without a plan: the most recent plans and runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RecentStatusView {
    pub schema: String,
    pub plans: Vec<PlanStatusView>,
    pub runs: Vec<RunStatusView>,
}

/// `kitx9-sweep/status@1`: one plan's state, or the recent plans and runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum StatusView {
    Plan(PlanStatusView),
    Recent(RecentStatusView),
}

/// One reason an item is, or is not, in a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ReasonView {
    /// Stable code, e.g. `held`, `protected`, `min_age`, `risk_filter`.
    pub code: String,
    pub message: String,
}

/// `kitx9-sweep/explain@1`: why an item is or is not in a plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExplainView {
    pub schema: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<ItemView>,
    /// The rule that matched, when the path is a scanned item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<RuleId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Risk>,
    pub in_plan: bool,
    /// The newest saved plan that contains the item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_hash: Option<PlanHash>,
    /// Why the item is not selected; empty when it is in a plan.
    pub reasons: Vec<ReasonView>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_view_follows_language_but_keeps_code() {
        let en = ErrorView::new(Lang::En, ErrorCode::ApprovalRequired, &[]);
        let vi = ErrorView::new(Lang::Vi, ErrorCode::ApprovalRequired, &[]);
        assert_eq!(en.code, vi.code);
        assert_eq!(en.exit_code, 75);
        let json = serde_json::to_value(&en).unwrap();
        assert_eq!(json["code"], "approval_required");
        assert_eq!(json["schema"], "kitx9-sweep/error@1");
    }
}

/// Stable identifier for an environment check run by `doctor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DoctorCheckCode {
    FullDiskAccess,
    LocalSnapshots,
    StateDirWritable,
    HomeVolumeSpace,
}

impl DoctorCheckCode {
    pub const fn code(self) -> &'static str {
        match self {
            DoctorCheckCode::FullDiskAccess => "full_disk_access",
            DoctorCheckCode::LocalSnapshots => "local_snapshots",
            DoctorCheckCode::StateDirWritable => "state_dir_writable",
            DoctorCheckCode::HomeVolumeSpace => "home_volume_space",
        }
    }
}

/// Outcome of a single `doctor` check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DoctorCheckStatus {
    Ok,
    Warn,
    Fail,
}

impl DoctorCheckStatus {
    pub const ALL: [DoctorCheckStatus; 3] = [
        DoctorCheckStatus::Ok,
        DoctorCheckStatus::Warn,
        DoctorCheckStatus::Fail,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            DoctorCheckStatus::Ok => "ok",
            DoctorCheckStatus::Warn => "warn",
            DoctorCheckStatus::Fail => "fail",
        }
    }

    /// Message key for the localized status label.
    pub fn label_key(self) -> String {
        format!("doctor.status.{}", self.code())
    }
}

/// One environment check reported by `doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DoctorCheckView {
    pub code: DoctorCheckCode,
    pub status: DoctorCheckStatus,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// `kitx9-sweep/doctor@1`: environment report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DoctorView {
    pub schema: String,
    pub version: String,
    pub os: crate::Os,
    pub lang: Lang,
    pub lang_source: i18n::LangSource,
    pub state_dir: String,
    pub config_dir: String,
    pub schema_version: u32,
    pub checks: Vec<DoctorCheckView>,
}
