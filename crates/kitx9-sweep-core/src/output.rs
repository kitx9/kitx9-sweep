//! JSON output documents. Field names and codes are stable English; text
//! fields (`message`, `reason`, `cost`, labels) are rendered in the selected
//! language from message keys.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::approval::{ApprovalMethod, ApprovedBy};
use crate::display;
use crate::i18n::{self, Lang};
use crate::{
    Approval, Bytes, Category, ErrorCode, ExitCode, HeldBy, Item, ItemId, Plan, PlanAction,
    PlanHash, Policy, PolicyHash, PolicyState, Risk, RuleId, RunEntry, RunId, RunStatus,
    TicketSkipReason, Timestamp, Totals, schema_tag,
};

/// `kitx9-sweep/error@6`: printed on stdout for every failed command.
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

/// Why the engine would not plan an item a human selects: a stable code and
/// the message key that explains it. Computed only by the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Excluded {
    pub code: &'static str,
    pub message_key: &'static str,
}

/// `kitx9-sweep/item@5`: an item as shown to agents and humans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ItemView {
    pub schema: String,
    pub id: ItemId,
    pub path: String,
    pub category: Category,
    pub risk: Risk,
    #[serde(flatten)]
    pub bytes: Bytes,
    /// Short, plain-language name for people who are not developers, e.g.
    /// "Xcode build files". The rule id stays in `rule`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// One line on what cleaning it means, e.g. "Rebuilds automatically the
    /// next time you build."
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consequence: Option<String>,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost: Option<String>,
    pub rule: RuleId,
    pub held_by: Vec<HeldBy>,
    /// Part of the item is protected: it can never be planned.
    #[serde(default)]
    pub contains_protected: bool,
    /// When the project the item belongs to was last used (newest change
    /// under the item, unix ms). Present for project build folders only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_ms: Option<i64>,
    pub selected: bool,
    /// Whether the engine would plan this item if a human selected it.
    /// Surfaces lock the items where this is false, so a ticked item never
    /// silently drops out of the plan.
    pub plannable: bool,
    /// Why the item cannot be planned; present exactly when `plannable` is
    /// false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exclusion: Option<ReasonView>,
    /// Cleaned by its tool's own command, which cannot be undone, not by a
    /// move to the trash. The one-click clean never runs it, so the app
    /// locks the item.
    #[serde(default)]
    pub needs_terminal: bool,
}

impl ItemView {
    /// Renders `item`. `exclusion` is the engine's answer to "would a human
    /// selection of this item be planned"; `None` means it would. `action`
    /// is what the rules do to it (`Engine::action_for`).
    pub fn render(
        item: &Item,
        exclusion: Option<Excluded>,
        action: &PlanAction,
        lang: Lang,
    ) -> Self {
        Self {
            schema: schema_tag("item"),
            id: item.id.clone(),
            path: item.path.clone(),
            category: item.category,
            risk: item.risk,
            bytes: item.bytes,
            title: i18n::lookup(lang, &item.rule.title_key()),
            consequence: i18n::lookup(lang, &item.rule.consequence_key()),
            reason: i18n::text(lang, &item.reason_key),
            cost: item.cost_key.as_deref().map(|k| i18n::text(lang, k)),
            rule: item.rule.clone(),
            held_by: item.held_by.clone(),
            contains_protected: item.contains_protected,
            last_used_ms: item.last_used_ms,
            selected: item.selected,
            plannable: exclusion.is_none(),
            exclusion: exclusion.map(|e| ReasonView {
                code: e.code.to_owned(),
                message: i18n::text(lang, e.message_key),
            }),
            needs_terminal: matches!(action, PlanAction::NativeCommand { .. }),
        }
    }
}

/// A group of scan items (one category) in plain language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanGroupView {
    pub category: Category,
    /// The category's name, e.g. "Xcode".
    pub title: String,
    /// One line on what cleaning the group means.
    pub consequence: String,
}

impl ScanGroupView {
    pub fn render(category: Category, lang: Lang) -> Self {
        Self {
            category,
            title: i18n::text(lang, &category.label_key()),
            consequence: i18n::text(lang, &category.note_key()),
        }
    }
}

/// `kitx9-sweep/scan@5`: result of a scan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanView {
    pub schema: String,
    pub items: Vec<ItemView>,
    pub totals: Totals,
    /// One entry per category that has items, in order of first appearance.
    #[serde(default)]
    pub groups: Vec<ScanGroupView>,
}

impl ScanView {
    /// `exclusions[i]` is the engine's exclusion for `items[i]`
    /// (`Engine::selection_exclusions`) and `actions[i]` its action
    /// (`Engine::action_for`).
    pub fn render(
        items: &[Item],
        exclusions: &[Option<Excluded>],
        actions: &[PlanAction],
        lang: Lang,
    ) -> Self {
        debug_assert_eq!(items.len(), exclusions.len());
        debug_assert_eq!(items.len(), actions.len());
        Self {
            schema: schema_tag("scan"),
            items: items
                .iter()
                .zip(exclusions.iter().copied())
                .zip(actions)
                .map(|((i, e), a)| ItemView::render(i, e, a, lang))
                .collect(),
            totals: Totals::of(items),
            groups: {
                let mut seen: Vec<Category> = Vec::new();
                for item in items {
                    if !seen.contains(&item.category) {
                        seen.push(item.category);
                    }
                }
                seen.into_iter()
                    .map(|c| ScanGroupView::render(c, lang))
                    .collect()
            },
        }
    }
}

/// One step of a scan in progress, streamed to the desktop app at least once
/// per location checked. Not a stored document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanProgress {
    /// Locations checked so far.
    pub done: u32,
    /// Locations to check in this scan.
    pub total: u32,
    /// Plain-language name of the place just checked, in the selected
    /// language.
    pub current_label: String,
    /// The project folder the place is in; present for project build
    /// folders only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_root: Option<String>,
    /// Every place this scan checks, in order, each once. Sent with the
    /// first update only, so a surface can list the places still to come.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<ScanPlaceView>,
    /// Reclaimable bytes found so far; an estimate until the scan ends.
    pub found_bytes: u64,
}

/// One place a scan checks, as a surface names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanPlaceView {
    /// Plain-language name, in the selected language.
    pub label: String,
    /// The project folder, for project build folders.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// What kind of place it is, so a surface can group the places.
    pub category: Category,
}

/// Size and free space of the volume that holds the user's home directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DiskSpaceView {
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// Where the volume is mounted, e.g. `/`, `/System/Volumes/Data` or `C:\`.
    pub mount: String,
}

/// An item a one-click clean left alone, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CleanSkippedView {
    /// The item id.
    pub id: String,
    /// The item's plain-language title.
    pub title: String,
    /// Why it was left alone, in the selected language.
    pub reason: String,
}

/// Result of the desktop app's one-click clean (ADR 0011). Trashed bytes are
/// pending in the trash until it is emptied; nothing here is "freed".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct CleanResultView {
    pub run_id: RunId,
    /// Bytes moved to the trash.
    pub moved_bytes: u64,
    /// Items moved to the trash.
    pub item_count: u64,
    pub skipped: Vec<CleanSkippedView>,
    /// Free bytes on the home volume before the clean.
    pub free_before: u64,
    /// Free bytes on the home volume after the clean (the trash still holds
    /// what was moved).
    pub free_after: u64,
}

/// One item of a plan as shown to agents and humans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanItemView {
    #[serde(flatten)]
    pub item: ItemView,
    pub action: PlanAction,
    pub undoable: bool,
}

/// `kitx9-sweep/plan-view@5`: a plan with rendered text, the confirmation code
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
    /// Lifecycle of a saved plan; set by surfaces that list stored plans.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<PlanStatusCode>,
    /// The user's home directory, so a surface can show `~` paths.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_dir: Option<String>,
}

/// The JSON value of a saved plan's lifecycle status. The engine's
/// `PlanStatus` decides it (with the approval or run behind it) and maps to
/// this code; nothing else computes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatusCode {
    /// Waiting for a human approval.
    Pending,
    Approved,
    Expired,
    Applied,
}

impl PlanStatusCode {
    /// Stable wire name, the same as the JSON value.
    pub const fn as_str(self) -> &'static str {
        match self {
            PlanStatusCode::Pending => "pending",
            PlanStatusCode::Approved => "approved",
            PlanStatusCode::Expired => "expired",
            PlanStatusCode::Applied => "applied",
        }
    }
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
                    // A planned item was plannable when the plan was made.
                    item: ItemView::render(&p.item, None, &p.action, lang),
                    action: p.action.clone(),
                    undoable: p.action.undoable(),
                })
                .collect(),
            totals: plan.totals,
            shortfall_bytes: shortfall,
            file: None,
            status: None,
            home_dir: None,
        }
    }

    /// Adds the lifecycle status and home directory of a stored plan.
    pub fn with_status(mut self, status: PlanStatusCode, home_dir: Option<String>) -> Self {
        self.status = Some(status);
        self.home_dir = home_dir;
        self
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
    /// The auto-approve policy (ADR 0010).
    pub auto_approve: PolicyStateView,
}

impl PlanStatusView {
    pub fn render(
        plan_hash: &PlanHash,
        state: PlanState,
        expires_at: Timestamp,
        approval: Option<&Approval>,
        run_id: Option<&RunId>,
        auto_approve: PolicyStateView,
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
            approved_by: approval.map(|a| a.by),
            run_id: run_id.cloned(),
            next: i18n::format(lang, &state.next_key(), &[("hash", hash), ("run", run)]),
            auto_approve,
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
    /// The auto-approve policy (ADR 0010).
    pub auto_approve: PolicyStateView,
}

/// The auto-approve policy as `agent status`, `doctor` and `policy show`
/// report it. Times stay UTC milliseconds inside `policy`; `message` is the
/// state in words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyStateView {
    pub state: PolicyState,
    /// Hash of the stored document; its first four characters are the code a
    /// human typed to turn it on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy_hash: Option<PolicyHash>,
    /// The stored `policy@1` document, when one can be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub policy: Option<Policy>,
    pub message: String,
}

impl PolicyStateView {
    pub fn render(state: PolicyState, policy: Option<&Policy>, lang: Lang) -> Self {
        Self {
            state,
            policy_hash: policy.map(Policy::hash),
            policy: policy.cloned(),
            message: i18n::text(lang, &state.label_key()),
        }
    }
}

/// `kitx9-sweep/policy-status@1`: the body of `policy show --json` and
/// `agent policy`. Read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyView {
    pub schema: String,
    #[serde(flatten)]
    pub status: PolicyStateView,
}

impl PolicyView {
    pub fn new(status: PolicyStateView) -> Self {
        Self {
            schema: schema_tag("policy-status"),
            status,
        }
    }
}

/// `kitx9-sweep/status@2`: one plan's state, or the recent plans and runs.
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

/// `kitx9-sweep/explain@5`: why an item is or is not in a plan.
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

impl ExplainView {
    /// Builds the view from the facts `explain` found: the scanned `item`
    /// (when the path is one) with the engine's selection exclusion and action
    /// for it,
    /// the newest plan that holds it, and the reasons it is not in a plan.
    /// The engine's `Explanation::view` is the one caller.
    pub fn new(
        path: &str,
        item: Option<(&Item, Option<Excluded>, &PlanAction)>,
        plan_hash: Option<PlanHash>,
        reasons: &[Excluded],
        lang: Lang,
    ) -> Self {
        let view = item.map(|(i, e, a)| ItemView::render(i, e, a, lang));
        let item = item.map(|(i, ..)| i);
        Self {
            schema: schema_tag("explain"),
            path: path.to_owned(),
            item: view,
            rule: item.map(|i| i.rule.clone()),
            risk: item.map(|i| i.risk),
            in_plan: plan_hash.is_some(),
            plan_hash,
            reasons: reasons
                .iter()
                .map(|r| ReasonView {
                    code: r.code.to_owned(),
                    message: i18n::text(lang, r.message_key),
                })
                .collect(),
        }
    }

    /// The human text of `explain`, one fact per line. The view already holds
    /// the localized item reason and reason messages; `lang` renders labels.
    pub fn render(&self, lang: Lang) -> String {
        let mut out = String::new();
        let line = |out: &mut String, key: &str, args: &[(&str, &str)]| {
            out.push_str(&i18n::format(lang, key, args));
            out.push('\n');
        };
        line(&mut out, "explain.path", &[("path", &self.path)]);
        if let Some(item) = &self.item {
            line(&mut out, "explain.rule", &[("rule", item.rule.as_str())]);
            line(
                &mut out,
                "explain.risk",
                &[("risk", &i18n::text(lang, &item.risk.label_key()))],
            );
            line(
                &mut out,
                "explain.size",
                &[("size", &display::size(item.bytes.bytes_reclaimable))],
            );
            out.push_str(&format!("  {}\n", item.reason));
        }
        match &self.plan_hash {
            Some(PlanHash(hash)) => line(&mut out, "explain.in_plan", &[("hash", hash)]),
            None => {
                out.push_str(&i18n::text(lang, "explain.not_in_plan"));
                out.push('\n');
                for r in &self.reasons {
                    line(&mut out, "explain.reason_line", &[("message", &r.message)]);
                }
            }
        }
        out
    }
}

/// One run in `runs` and `runs show`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunSummaryView {
    pub id: RunId,
    pub started_at: Timestamp,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    pub plan_hash: PlanHash,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<ApprovedBy>,
    /// `gui_confirm` when the human approved by the in-app confirmation
    /// (ADR 0011); absent for a typed code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_method: Option<ApprovalMethod>,
    pub items: u64,
    pub freed: u64,
    /// Bytes still in the trash, in entries not yet restored or purged.
    pub pending_trash: u64,
    pub status: RunStatus,
    pub undone: bool,
}

/// A run file that could not be read and was left out of a listing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct SkippedRunView {
    pub id: RunId,
    /// The run file, as the state store names it.
    pub file: String,
}

/// `kitx9-sweep/runs@3`: recorded runs, newest first, and the run files that
/// could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunsView {
    pub schema: String,
    pub runs: Vec<RunSummaryView>,
    pub skipped: Vec<SkippedRunView>,
}

impl RunsView {
    pub fn new(runs: Vec<RunSummaryView>, skipped: Vec<SkippedRunView>) -> Self {
        Self {
            schema: schema_tag("runs"),
            runs,
            skipped,
        }
    }
}

/// `kitx9-sweep/run-detail@2`: one run with the outcome and trash state of
/// every entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RunDetailView {
    pub schema: String,
    #[serde(flatten)]
    pub summary: RunSummaryView,
    pub entries: Vec<RunEntry>,
}

impl RunDetailView {
    pub fn new(summary: RunSummaryView, entries: Vec<RunEntry>) -> Self {
        Self {
            schema: schema_tag("run-detail"),
            summary,
            entries,
        }
    }
}

/// Outcome of undoing one entry of a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "outcome", rename_all = "snake_case")]
pub enum UndoOutcomeView {
    /// The trashed item was restored to its original path.
    Restored,
    /// An earlier undo already restored it.
    AlreadyRestored,
    /// The trashed item is no longer in the trash (purged or removed).
    Gone,
    /// Native cleanup commands cannot be undone.
    NotUndoable,
    /// The entry was skipped or failed during apply, so nothing was trashed.
    NothingToUndo,
    /// Left in the trash: the object at the trash path is not provably the
    /// one this run trashed.
    Skipped { reason: TicketSkipReason },
    /// Restoring the item failed (the original path is occupied, or I/O).
    Failed { detail: String },
}

/// Per-entry result of an undo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UndoEntryView {
    pub item_id: ItemId,
    pub path: String,
    #[serde(flatten)]
    pub outcome: UndoOutcomeView,
}

/// `kitx9-sweep/undo@1`: result of undoing a run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct UndoReportView {
    pub schema: String,
    pub run_id: RunId,
    pub status: RunStatus,
    pub restored_count: u64,
    pub gone_count: u64,
    pub not_undoable_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub entries: Vec<UndoEntryView>,
}

impl UndoReportView {
    /// `true` when at least one entry could not be restored.
    pub fn is_partial(&self) -> bool {
        self.gone_count > 0
            || self.failed_count > 0
            || self.not_undoable_count > 0
            || self.skipped_count > 0
    }

    /// `0` on full restore, `3` on partial restore.
    pub fn exit_code(&self) -> ExitCode {
        if self.is_partial() {
            ExitCode::Partial
        } else {
            ExitCode::Success
        }
    }
}

/// `kitx9-sweep/purge@2`: result of a purge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PurgeReportView {
    pub schema: String,
    pub purged_items: u64,
    pub freed_bytes: u64,
    pub skipped_young: u64,
    /// Entries left alone because the object at the trash path is not
    /// provably the one this tool trashed.
    pub skipped_identity: u64,
    /// Entries no longer in the trash (emptied or restored by hand).
    pub gone: u64,
    /// Run files that could not be read. Nothing was deleted for them.
    pub skipped_runs: Vec<SkippedRunView>,
}

impl Default for PurgeReportView {
    fn default() -> Self {
        Self {
            schema: schema_tag("purge"),
            purged_items: 0,
            freed_bytes: 0,
            skipped_young: 0,
            skipped_identity: 0,
            gone: 0,
            skipped_runs: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_view_follows_language_but_keeps_code() {
        let en = ErrorView::new(Lang::En, ErrorCode::PendingApproval, &[]);
        let vi = ErrorView::new(Lang::Vi, ErrorCode::PendingApproval, &[]);
        assert_eq!(en.code, vi.code);
        assert_eq!(en.exit_code, 75);
        let json = serde_json::to_value(&en).unwrap();
        assert_eq!(json["code"], "pending_approval");
        assert_eq!(json["schema"], "kitx9-sweep/error@6");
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
    AutoApprove,
}

impl DoctorCheckCode {
    pub const fn code(self) -> &'static str {
        match self {
            DoctorCheckCode::FullDiskAccess => "full_disk_access",
            DoctorCheckCode::LocalSnapshots => "local_snapshots",
            DoctorCheckCode::StateDirWritable => "state_dir_writable",
            DoctorCheckCode::HomeVolumeSpace => "home_volume_space",
            DoctorCheckCode::AutoApprove => "auto_approve",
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

/// `kitx9-sweep/doctor@2`: environment report.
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

impl DoctorView {
    /// The exit code `doctor` ends with: 77 when Full Disk Access is
    /// missing, 1 when any other check failed, else 0. Warnings do not fail.
    pub fn exit_code(&self) -> crate::ExitCode {
        let failed = |code| {
            self.checks
                .iter()
                .any(|c| c.code == code && c.status == DoctorCheckStatus::Fail)
        };
        if failed(DoctorCheckCode::FullDiskAccess) {
            crate::ExitCode::NoPermission
        } else if self
            .checks
            .iter()
            .any(|c| c.status == DoctorCheckStatus::Fail)
        {
            crate::ExitCode::Error
        } else {
            crate::ExitCode::Success
        }
    }
}

/// Whether the app can read what it needs, summarized from `doctor`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PermissionSummary {
    /// Nothing is missing (including OSes that need no extra permission).
    Ok,
    /// Full Disk Access is missing or the state directory is not writable.
    Missing,
    /// The permission could not be determined.
    Unknown,
}

/// Total and free bytes of the home volume, as the OS reports them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VolumeUsageView {
    pub total_bytes: u64,
    pub free_bytes: u64,
}

/// The latest stored scan, summarized.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct LatestScanView {
    pub created_at: Timestamp,
    /// Totals over every item of the scan. Sizes keep their `estimate` flag.
    pub totals: Totals,
}

/// `kitx9-sweep/overview@1`: the numbers behind the desktop Home page. Every
/// value comes from the engine; a value it cannot know is absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct OverviewView {
    pub schema: String,
    /// `None` when the OS could not report the volume.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_volume: Option<VolumeUsageView>,
    /// `None` when no scan was stored yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_scan: Option<LatestScanView>,
    /// Plans neither approved, applied nor expired.
    pub plans_waiting_for_approval: u64,
    /// Bytes still in the trash across all runs.
    pub pending_trash_bytes: u64,
    /// Run files that could not be read; their trash bytes are not counted.
    pub runs_skipped: u64,
    /// The three most recent runs, newest first.
    pub recent_runs: Vec<RunSummaryView>,
    pub permission: PermissionSummary,
}
