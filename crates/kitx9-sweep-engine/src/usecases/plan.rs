//! `plan` and `explain`: turn scan items into an immutable, hashed plan, and
//! say why an item is or is not in one.
//!
//! * The plan is built from the latest stored scan. When there is none, or it
//!   is older than [`MAX_SCAN_AGE_MS`], a fresh scan is run and stored first.
//! * Held items, protected items (by risk or by the guard) and items kept
//!   unselected by their rule's `min_age_days` are never planned, whatever
//!   the filters say. Items the scan left unselected because part of them is
//!   protected are skipped too.
//! * `risks` defaults to `regenerable` and `redownload`. `user_data` is
//!   planned only when asked for by name.
//! * With `free_bytes`, items are taken cheapest first (lower risk, then
//!   larger) until the reclaimable total reaches the target; a target that
//!   cannot be met is reported as a shortfall. Without it, every eligible
//!   item is planned, in path order.
//! * An item whose rule has a native cleanup command is planned as that
//!   command (not undoable); every other item is moved to the trash.
//! * [`Engine::plan_selected`] plans exactly the items a human ticked, or
//!   refuses with every id it will not plan. [`Engine::selection_exclusions`]
//!   is the same rule ahead of time, so a surface can lock those items.
//! * [`Engine::plan_status`] is the one place a plan's lifecycle status is
//!   decided; [`PlanStatus`] carries the approval or run behind it.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::Path;

use kitx9_sweep_core::output::{Excluded, ExplainView, PlanStatusCode};
use kitx9_sweep_core::{
    Approval, Item, ItemId, Lang, Os, Plan, PlanAction, PlanHash, PlanItem, Risk, Run, RunId,
    RunOutcome, RunStatus, ScanRecord, Timestamp,
};

use crate::error::SelectionError;
use crate::usecases::guard::{Guard, GuardVerdict};
use crate::usecases::scan::{
    CancelToken, MIN_AGE_KEY, ScanBudget, ScanRequest, ScanStep, is_inside, same_components,
};
use crate::{Engine, EngineError};

/// A stored scan older than this is not reused.
pub const MAX_SCAN_AGE_MS: i64 = 3_600_000;

const DAY_MS: i64 = 86_400_000;

/// Risks planned when the request names none.
pub const DEFAULT_RISKS: [Risk; 2] = [Risk::Regenerable, Risk::Redownload];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanRequest {
    /// How to scan when the stored scan is missing or stale.
    pub scan: ScanRequest,
    /// `--free`: pick the cheapest items until this many bytes are reclaimable.
    pub free_bytes: Option<u64>,
    /// Risks to include; empty means the defaults (`regenerable`, `redownload`).
    pub risks: Vec<Risk>,
    /// Skip items whose reclaimable size is below this.
    pub min_size: Option<u64>,
    /// Only items not modified for this many days.
    pub older_than_days: Option<u32>,
}

impl PlanRequest {
    /// The request a human selection is planned under: every risk a plan
    /// may hold, no size or age filter. The human picked the items.
    pub fn selection() -> Self {
        Self {
            risks: vec![Risk::Regenerable, Risk::Redownload, Risk::UserData],
            ..Self::default()
        }
    }

    fn allows(&self, risk: Risk) -> bool {
        if self.risks.is_empty() {
            DEFAULT_RISKS.contains(&risk)
        } else {
            self.risks.contains(&risk)
        }
    }
}

/// The result of planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanOutcome {
    pub plan: Plan,
    /// Bytes still missing when `free_bytes` could not be met.
    pub shortfall: Option<u64>,
    /// Whether the plan was written to the state store (empty plans are not).
    pub saved: bool,
}

/// Where a saved plan stands, decided only by [`Engine::plan_status`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanStatus {
    /// Waiting for a human approval.
    Pending,
    /// A valid approval covers it; it can be applied.
    Approved(Approval),
    /// Past its expiry without being applied.
    Expired,
    /// A run used its approval up; carries the newest such run.
    Applied(RunId),
}

impl PlanStatus {
    /// The JSON value of this status.
    pub fn code(&self) -> PlanStatusCode {
        match self {
            PlanStatus::Pending => PlanStatusCode::Pending,
            PlanStatus::Approved(_) => PlanStatusCode::Approved,
            PlanStatus::Expired => PlanStatusCode::Expired,
            PlanStatus::Applied(_) => PlanStatusCode::Applied,
        }
    }
}

/// A saved plan with its status, read at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPlan {
    pub plan: Plan,
    pub status: PlanStatus,
}

/// Summary of a saved plan, returned newest first by [`Engine::list_plans`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSummary {
    pub plan_hash: PlanHash,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub items: u64,
    pub bytes_reclaimable: u64,
    pub estimate: bool,
    pub status: PlanStatus,
}

/// Why an item is not in a plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Exclusion {
    /// A running process holds it, or holders could not be determined.
    Held,
    /// On the protected list; carries the `protect.*` message key.
    Protected(&'static str),
    /// Risk `protected`: never part of a plan.
    ProtectedRisk,
    /// Newer than the rule's `min_age_days`.
    MinAge,
    /// Its risk is not among the requested risks.
    RiskFilter,
    /// The scan left it unselected (part of it is protected).
    NotSelected,
    TooSmall,
    /// Newer than `--older-than`, or its age is unknown.
    TooNew,
    /// It qualifies, but no saved plan contains it.
    NotInPlan,
    /// It contains scanned items that are not in the plan, so trashing it
    /// would take them too.
    ContainsOthers,
    /// Something inside the item is on the protected list.
    ContainsProtected,
}

impl From<&Exclusion> for Excluded {
    fn from(e: &Exclusion) -> Self {
        Excluded {
            code: e.code(),
            message_key: e.message_key(),
        }
    }
}

impl Exclusion {
    /// Stable code for JSON.
    pub const fn code(&self) -> &'static str {
        match self {
            Exclusion::Held => "held",
            Exclusion::Protected(_) => "protected",
            Exclusion::ProtectedRisk => "protected_risk",
            Exclusion::MinAge => "min_age",
            Exclusion::RiskFilter => "risk_filter",
            Exclusion::NotSelected => "not_selected",
            Exclusion::TooSmall => "too_small",
            Exclusion::TooNew => "too_new",
            Exclusion::NotInPlan => "not_in_plan",
            Exclusion::ContainsOthers => "contains_others",
            Exclusion::ContainsProtected => "contains_protected",
        }
    }

    /// Message key for the localized explanation.
    pub const fn message_key(&self) -> &'static str {
        match self {
            Exclusion::Held => "explain.reason.held",
            Exclusion::Protected(key) => key,
            Exclusion::ProtectedRisk => "explain.reason.protected_risk",
            Exclusion::MinAge => "explain.reason.min_age",
            Exclusion::RiskFilter => "explain.reason.risk_filter",
            Exclusion::NotSelected => "explain.reason.not_selected",
            Exclusion::TooSmall => "explain.reason.too_small",
            Exclusion::TooNew => "explain.reason.too_new",
            Exclusion::NotInPlan => "explain.reason.not_in_plan",
            Exclusion::ContainsOthers => "explain.reason.contains_others",
            Exclusion::ContainsProtected => "explain.reason.contains_protected",
        }
    }
}

impl Explanation {
    /// The `explain@5` document: the one conversion every surface uses.
    pub fn view(&self, lang: Lang) -> ExplainView {
        let reasons: Vec<Excluded> = self.reasons.iter().map(Excluded::from).collect();
        ExplainView::new(
            &self.path,
            self.item
                .as_ref()
                .zip(self.action.as_ref())
                .map(|(i, a)| (i, self.selection.as_ref().map(Excluded::from), a)),
            self.plan_hash.clone(),
            &reasons,
            lang,
        )
    }
}

/// The answer of `explain`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explanation {
    /// The path asked about (the item's path, or the path as typed).
    pub path: String,
    /// The scan item, absent when the path is only known to be protected.
    pub item: Option<Item>,
    /// Hash of the newest unexpired saved plan containing the item.
    pub plan_hash: Option<PlanHash>,
    /// Empty when the item is in a plan.
    pub reasons: Vec<Exclusion>,
    /// Why a human selection of the item would not be planned; `None` when
    /// it would be. See [`Engine::selection_exclusions`].
    pub selection: Option<Exclusion>,
    /// What the rules do to the item; present exactly when `item` is.
    pub action: Option<PlanAction>,
}

impl Engine {
    /// Runs a scan and stores it as the latest scan.
    pub fn scan_and_save(&self, request: &ScanRequest) -> Result<Vec<Item>, EngineError> {
        self.scan_and_save_with_progress(request, &CancelToken::new(), &|_| {})
    }

    /// [`Engine::scan_and_save`], reporting each location checked to
    /// `on_step` (see [`Engine::scan_with_progress`]).
    ///
    /// Only the newest saving scan of this engine (and its clones) saves:
    /// starting one cancels the one still running, and a scan that was
    /// cancelled, by `cancel`, [`Engine::cancel_scan`] or a newer scan,
    /// returns [`EngineError::Cancelled`] and leaves the latest scan as it
    /// was.
    pub fn scan_and_save_with_progress(
        &self,
        request: &ScanRequest,
        cancel: &CancelToken,
        on_step: &(dyn Fn(&ScanStep<'_>) + Sync),
    ) -> Result<Vec<Item>, EngineError> {
        let generation = {
            let mut slot = self.scans().lock().unwrap_or_else(|e| e.into_inner());
            if let Some(older) = slot.current.replace(cancel.clone()) {
                older.cancel();
            }
            slot.generation += 1;
            slot.generation
        };
        let scanned = self.scan_with_progress(request, ScanBudget::default(), cancel, on_step);
        // Checked and saved under the lock, so an older scan can never save
        // after a newer one.
        let mut slot = self.scans().lock().unwrap_or_else(|e| e.into_inner());
        let newest = slot.generation == generation;
        if newest {
            slot.current = None;
        }
        let items = scanned?;
        if !newest || cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let record = ScanRecord::new(self.ports().clock.now(), items.clone());
        self.ports().state.save_scan(&record)?;
        Ok(items)
    }

    /// Cancels the saving scan that is running, if any (see
    /// [`Engine::scan_and_save_with_progress`]). The latest saved scan stays.
    pub fn cancel_scan(&self) {
        let slot = self.scans().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(current) = &slot.current {
            current.cancel();
        }
    }

    /// For each of `items` (one scan), why [`Engine::plan_selected`] would
    /// refuse it, or `None` when a human may select it. Surfaces lock the
    /// refused items, so a ticked item never drops out of a plan unseen.
    ///
    /// The rule is the one `plan_selected` applies: every exclusion under
    /// [`PlanRequest::selection`] (held, protected, minimum age, left
    /// unselected by the scan), and any item that contains another scanned
    /// item, which a plan never takes.
    pub fn selection_exclusions(
        &self,
        items: &[Item],
    ) -> Result<Vec<Option<Exclusion>>, EngineError> {
        let now = self.ports().clock.now();
        let guard = self.guard(&self.ports().state.state_dir(), &[])?;
        let request = PlanRequest::selection();
        Ok(items
            .iter()
            .map(|i| self.selection_exclusion(&guard, i, items, &request, now))
            .collect())
    }

    fn selection_exclusion(
        &self,
        guard: &Guard,
        item: &Item,
        all: &[Item],
        request: &PlanRequest,
        now: Timestamp,
    ) -> Option<Exclusion> {
        use crate::usecases::scan::is_inside;
        let os = self.os();
        if let Some(first) = self
            .exclusions(guard, item, request, now)
            .into_iter()
            .next()
        {
            return Some(first);
        }
        all.iter()
            .any(|o| is_inside(os, &item.path, &o.path))
            .then_some(Exclusion::ContainsOthers)
    }

    /// Plans exactly the latest-scan items with `ids`, as a human selected
    /// them, and saves the plan.
    ///
    /// The selection is planned whole or refused: no ids, no stored scan,
    /// an id not in the scan, or an id [`Engine::selection_exclusions`]
    /// refuses is an [`EngineError::Selection`] naming every such id.
    /// Duplicate ids count once.
    pub fn plan_selected(&self, ids: &[ItemId]) -> Result<PlanOutcome, EngineError> {
        if ids.is_empty() {
            return Err(SelectionError::Empty.into());
        }
        let record = self.latest_scan()?.ok_or(SelectionError::NoScan)?;
        let now = self.ports().clock.now();
        let guard = self.guard(&self.ports().state.state_dir(), &[])?;
        let request = PlanRequest::selection();
        let mut seen = HashSet::new();
        let (mut unknown, mut refused, mut picked) = (Vec::new(), Vec::new(), Vec::new());
        for id in ids {
            if !seen.insert(id) {
                continue;
            }
            let Some(item) = record.items.iter().find(|i| &i.id == id) else {
                unknown.push(id.clone());
                continue;
            };
            match self.selection_exclusion(&guard, item, &record.items, &request, now) {
                Some(why) => refused.push((id.clone(), why)),
                None => picked.push(item),
            }
        }
        if !unknown.is_empty() || !refused.is_empty() {
            return Err(SelectionError::Rejected { unknown, refused }.into());
        }
        picked.sort_by(|a, b| a.path.cmp(&b.path));
        let items = picked
            .into_iter()
            .map(|i| Item {
                selected: true,
                ..i.clone()
            })
            .collect::<Vec<_>>();
        self.save_new_plan(items.iter().collect(), now, None)
    }

    /// The stored scan when it is fresh enough, otherwise a new one.
    fn fresh_scan(&self, request: &ScanRequest) -> Result<Vec<Item>, EngineError> {
        let now = self.ports().clock.now().unix_ms();
        if let Some(record) = self.ports().state.load_latest_scan()? {
            let age = now - record.created_at.unix_ms();
            if (0..=MAX_SCAN_AGE_MS).contains(&age) {
                return Ok(record.items);
            }
        }
        self.scan_and_save(request)
    }

    /// Why `item` cannot be planned under `request`; empty means eligible.
    fn exclusions(
        &self,
        guard: &Guard,
        item: &Item,
        request: &PlanRequest,
        now: Timestamp,
    ) -> Vec<Exclusion> {
        let mut out = Vec::new();
        if !item.risk.plannable() {
            out.push(Exclusion::ProtectedRisk);
        }
        match self.guard_check(guard, Path::new(&item.path)) {
            Ok(None) => {
                if !item.held_by.is_empty() {
                    out.push(Exclusion::Held);
                }
            }
            Ok(Some(GuardVerdict::Protected(m))) => out.push(Exclusion::Protected(
                GuardVerdict::Protected(m).reason_key(),
            )),
            // Held, or the holders cannot be read: fail closed.
            Ok(Some(_)) | Err(_) => out.push(Exclusion::Held),
        }
        if item.contains_protected {
            out.push(Exclusion::ContainsProtected);
        }
        if item.cost_key.as_deref() == Some(MIN_AGE_KEY) {
            out.push(Exclusion::MinAge);
        }
        if !request.allows(item.risk) {
            out.push(Exclusion::RiskFilter);
        } else if item.risk.auto_selectable()
            && !item.selected
            && !item.contains_protected
            && item.held_by.is_empty()
            && item.cost_key.as_deref() != Some(MIN_AGE_KEY)
        {
            out.push(Exclusion::NotSelected);
        }
        if request
            .min_size
            .is_some_and(|min| item.bytes.bytes_reclaimable < min)
        {
            out.push(Exclusion::TooSmall);
        }
        if let Some(days) = request.older_than_days {
            let cutoff = now.unix_ms().saturating_sub(i64::from(days) * DAY_MS);
            if !item.identity.is_some_and(|id| id.mtime.unix_ms() <= cutoff) {
                out.push(Exclusion::TooNew);
            }
        }
        out
    }

    /// The action the rules give `item`: its rule's native command, or a
    /// move to the trash.
    pub fn action_for(&self, item: &Item) -> PlanAction {
        match self.rules().get(&item.rule).and_then(|r| r.native.as_ref()) {
            Some(n) => PlanAction::NativeCommand {
                program: n.program.clone(),
                args: n.args.clone(),
            },
            None => PlanAction::Trash,
        }
    }

    /// Builds a plan from the latest scan and saves it to the state store.
    pub fn plan(&self, request: &PlanRequest) -> Result<PlanOutcome, EngineError> {
        let items = self.fresh_scan(&request.scan)?;
        self.plan_from(&items, request)
    }

    /// Builds a plan from `items` and saves it. Protected and held items are
    /// rejected even if present in the input.
    pub(crate) fn plan_from(
        &self,
        items: &[Item],
        request: &PlanRequest,
    ) -> Result<PlanOutcome, EngineError> {
        let ports = self.ports();
        let now = ports.clock.now();
        let guard = self.guard(&ports.state.state_dir(), &[])?;
        let eligible: Vec<&Item> = items
            .iter()
            .filter(|i| self.exclusions(&guard, i, request, now).is_empty())
            .collect();
        let os = self.os();
        let (mut eligible, _) = split_ancestors(os, items, eligible);

        let mut shortfall = None;
        if let Some(target) = request.free_bytes {
            eligible.retain(|i| i.bytes.bytes_reclaimable > 0);
            eligible.sort_by(|a, b| {
                (a.risk, Reverse(a.bytes.bytes_reclaimable), &a.path).cmp(&(
                    b.risk,
                    Reverse(b.bytes.bytes_reclaimable),
                    &b.path,
                ))
            });
            let mut total = 0u64;
            let mut picked = Vec::new();
            for item in eligible {
                if total >= target {
                    break;
                }
                total = total.saturating_add(item.bytes.bytes_reclaimable);
                picked.push(item);
            }
            if total < target {
                shortfall = Some(target - total);
            }
            eligible = picked;
        } else {
            eligible.sort_by(|a, b| a.path.cmp(&b.path));
        }
        self.save_new_plan(eligible, now, shortfall)
    }

    /// Builds the plan of `eligible` (in order) and saves it unless empty.
    fn save_new_plan(
        &self,
        eligible: Vec<&Item>,
        now: Timestamp,
        shortfall: Option<u64>,
    ) -> Result<PlanOutcome, EngineError> {
        let os = self.os();
        let plan_items = eligible
            .into_iter()
            .map(|i| PlanItem {
                item: i.clone(),
                action: self.action_for(i),
            })
            .collect::<Vec<_>>();
        let plan = Plan::new(self.os(), now, plan_items);
        debug_assert!(
            plan.items.iter().all(|a| plan
                .items
                .iter()
                .all(|d| !crate::usecases::scan::is_inside(os, &a.item.path, &d.item.path))),
            "a plan never holds an ancestor and its descendant"
        );
        let saved = !plan.items.is_empty();
        if saved {
            self.ports().state.save_plan(&plan)?;
        }
        Ok(PlanOutcome {
            plan,
            shortfall,
            saved,
        })
    }

    /// Explains an item by id or path: its rule and risk, whether it is in a
    /// saved plan, and if not, every reason it is left out under the default
    /// filters.
    pub fn explain(&self, target: &str) -> Result<Explanation, EngineError> {
        let ports = self.ports();
        let now = ports.clock.now();
        let guard = self.guard(&ports.state.state_dir(), &[])?;
        let items = self.fresh_scan(&ScanRequest::default())?;
        let os = self.os();
        let Some(item) = items
            .iter()
            .find(|i| i.id.0 == target || same_path(os, &i.path, target))
        else {
            return match self.guard_check(&guard, Path::new(target))? {
                Some(GuardVerdict::Protected(m)) => {
                    let why = Exclusion::Protected(GuardVerdict::Protected(m).reason_key());
                    Ok(Explanation {
                        path: target.to_owned(),
                        item: None,
                        plan_hash: None,
                        reasons: vec![why.clone()],
                        selection: Some(why),
                        action: None,
                    })
                }
                _ => Err(EngineError::Port(crate::PortError::NotFound(
                    target.to_owned(),
                ))),
            };
        };

        let mut newest: Option<(Timestamp, PlanHash)> = None;
        for hash in ports.state.list_plans()? {
            let Ok(plan) = ports.state.load_plan(&hash) else {
                continue;
            };
            if plan.is_expired(now) || !plan.items.iter().any(|p| p.item.path == item.path) {
                continue;
            }
            if newest.as_ref().is_none_or(|(at, _)| plan.created_at > *at) {
                newest = Some((plan.created_at, plan.plan_hash));
            }
        }
        let plan_hash = newest.map(|(_, h)| h);
        let mut reasons = Vec::new();
        if plan_hash.is_none() {
            reasons = self.exclusions(&guard, item, &PlanRequest::default(), now);
            if reasons.is_empty() {
                let request = PlanRequest::default();
                let eligible: Vec<&Item> = items
                    .iter()
                    .filter(|i| self.exclusions(&guard, i, &request, now).is_empty())
                    .collect();
                let (_, contains) = split_ancestors(os, &items, eligible);
                if contains.iter().any(|p| p == &item.path) {
                    reasons.push(Exclusion::ContainsOthers);
                }
            }
            if reasons.is_empty() {
                reasons.push(Exclusion::NotInPlan);
            }
        }
        let selection =
            self.selection_exclusion(&guard, item, &items, &PlanRequest::selection(), now);
        Ok(Explanation {
            path: item.path.clone(),
            item: Some(item.clone()),
            plan_hash,
            reasons,
            selection,
            action: Some(self.action_for(item)),
        })
    }

    /// Lists all saved plans in the state store, newest first.
    ///
    /// Unreadable or corrupt plan files are skipped so one bad file does not
    /// hide valid plans. Each summary carries its current [`PlanStatus`].
    pub fn list_plans(&self) -> Result<Vec<PlanSummary>, EngineError> {
        let now = self.ports().clock.now();
        let applied = self.applied_runs()?;
        let hashes = self.ports().state.list_plans()?;
        let mut summaries = Vec::with_capacity(hashes.len());
        for hash in hashes {
            let Ok(plan) = self.ports().state.load_plan(&hash) else {
                continue;
            };
            let status = self.plan_status_at(&plan, now, &applied);
            summaries.push(PlanSummary {
                plan_hash: plan.plan_hash,
                created_at: plan.created_at,
                expires_at: plan.expires_at,
                items: plan.totals.items,
                bytes_reclaimable: plan.totals.bytes.bytes_reclaimable,
                estimate: plan.totals.bytes.estimate,
                status,
            });
        }
        summaries.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| a.plan_hash.cmp(&b.plan_hash))
        });
        Ok(summaries)
    }

    /// Loads one saved plan by its hash and verifies its content hash.
    pub fn load_plan(&self, hash: &PlanHash) -> Result<Plan, EngineError> {
        let plan = self.ports().state.load_plan(hash)?;
        if !plan.verify_hash() || &plan.plan_hash != hash {
            return Err(EngineError::PlanHashMismatch);
        }
        Ok(plan)
    }

    /// Loads a saved plan with its current status.
    pub fn stored_plan(&self, hash: &PlanHash) -> Result<StoredPlan, EngineError> {
        let plan = self.load_plan(hash)?;
        let status = self.plan_status(&plan)?;
        Ok(StoredPlan { plan, status })
    }

    /// The current lifecycle status of `plan`: `Applied` (with the run)
    /// once a run used its approval up, else `Expired` past its expiry,
    /// else `Approved` (with the approval) when one covers it, else
    /// `Pending`. Every surface and `agent status` use this one rule.
    pub fn plan_status(&self, plan: &Plan) -> Result<PlanStatus, EngineError> {
        let now = self.ports().clock.now();
        let applied = self.applied_runs()?;
        Ok(self.plan_status_at(plan, now, &applied))
    }

    /// The newest run that used up the approval of plan `hash`, if any.
    /// See [`run_uses_approval`] for which runs count.
    pub fn applied_run(&self, hash: &PlanHash) -> Result<Option<RunId>, EngineError> {
        Ok(self.applied_runs()?.remove(hash))
    }

    /// Refuses `plan` when a run already used its approval up: an approval
    /// is good for one apply. Undoing that run does not give it back.
    ///
    /// Fails closed: when any run file cannot be read, the plan may have been
    /// applied in it, so this refuses with [`EngineError::RunUnreadable`]
    /// naming the file.
    pub(crate) fn ensure_not_applied(&self, plan: &Plan) -> Result<(), EngineError> {
        let scan = self.scan_runs()?;
        if let Some(bad) = scan.skipped.into_iter().next() {
            return Err(EngineError::RunUnreadable(bad.file));
        }
        let newest = scan
            .runs
            .iter()
            .filter(|r| r.plan_hash == plan.plan_hash && run_uses_approval(r))
            .max_by_key(|r| r.started_at);
        match newest {
            Some(run) => Err(EngineError::PlanAlreadyApplied(run.id.clone())),
            None => Ok(()),
        }
    }

    /// Checks a plan, which may come from an untrusted file, against this
    /// engine's rules: a known schema version; for every item, its rule
    /// known, its path one that rule targets on this OS (the scanner's own
    /// matching, see [`Engine::rule_targets_path`]), its category, risk and
    /// reason exactly the rule's, and its action exactly the one the rule
    /// gives (the same native command and arguments, or a trash move); no
    /// path twice and no item inside another; and totals that are the sum
    /// of the items. The hash cannot vouch for any of this: whoever wrote
    /// the file computed it. Held, protected and changed paths are checked
    /// again on the file system right before each action.
    pub(crate) fn check_plan_rules(&self, plan: &Plan) -> Result<(), EngineError> {
        if !plan.has_known_schema() {
            return Err(EngineError::InvalidPlan(format!(
                "unknown schema {:?}",
                plan.schema
            )));
        }
        let os = self.os();
        for (i, plan_item) in plan.items.iter().enumerate() {
            let item = &plan_item.item;
            let Some(rule) = self.rules().get(&item.rule) else {
                return Err(EngineError::InvalidPlan(format!(
                    "{}: unknown rule {}",
                    item.path, item.rule
                )));
            };
            if !self.rule_targets_path(rule, &item.path) {
                return Err(EngineError::InvalidPlan(format!(
                    "{}: not a path rule {} targets on this system",
                    item.path, item.rule
                )));
            }
            if item.category != rule.category
                || item.risk != rule.risk
                || item.reason_key != rule.reason_key
            {
                return Err(EngineError::InvalidPlan(format!(
                    "{}: category, risk or reason differ from rule {}",
                    item.path, item.rule
                )));
            }
            if plan.items[..i].iter().any(|o| {
                same_components(os, &o.item.path, &item.path)
                    || is_inside(os, &o.item.path, &item.path)
                    || is_inside(os, &item.path, &o.item.path)
            }) {
                return Err(EngineError::InvalidPlan(format!(
                    "{}: overlaps another item of the plan",
                    item.path
                )));
            }
            if plan_item.action != self.action_for(item) {
                return Err(EngineError::InvalidPlan(format!(
                    "{}: the action differs from what rule {} does",
                    item.path, item.rule
                )));
            }
        }
        if !plan.totals_match() {
            return Err(EngineError::InvalidPlan(
                "the totals differ from the sum of the items".to_owned(),
            ));
        }
        Ok(())
    }

    /// For every plan with a run that used its approval up, the newest
    /// such run. Unreadable run files are skipped here (this feeds
    /// displays); `ensure_not_applied` is the check that refuses on them.
    pub(crate) fn applied_runs(&self) -> Result<HashMap<PlanHash, RunId>, EngineError> {
        let mut newest: HashMap<PlanHash, (Timestamp, RunId)> = HashMap::new();
        for run in self.scan_runs()?.runs {
            if !run_uses_approval(&run) {
                continue;
            }
            let newer = newest
                .get(&run.plan_hash)
                .is_none_or(|(at, id)| (run.started_at, &run.id) >= (*at, id));
            if newer {
                newest.insert(run.plan_hash, (run.started_at, run.id));
            }
        }
        Ok(newest.into_iter().map(|(h, (_, id))| (h, id)).collect())
    }

    pub(crate) fn plan_status_at(
        &self,
        plan: &Plan,
        now: Timestamp,
        applied: &HashMap<PlanHash, RunId>,
    ) -> PlanStatus {
        if let Some(run_id) = applied.get(&plan.plan_hash) {
            return PlanStatus::Applied(run_id.clone());
        }
        if plan.is_expired(now) {
            return PlanStatus::Expired;
        }
        match self.ports().state.load_approval(&plan.plan_hash) {
            Ok(Some(a)) if a.covers(&plan.plan_hash, now) => PlanStatus::Approved(a),
            _ => PlanStatus::Pending,
        }
    }
}

/// Whether `run` used up its plan's approval: every run that finished
/// (completed, partial, or undone since), and a failed run that trashed or
/// ran anything. A failed run that touched nothing (it stopped before its
/// first action) leaves the approval usable.
pub(crate) fn run_uses_approval(run: &Run) -> bool {
    run.status != RunStatus::Failed
        || run.entries.iter().any(|e| {
            matches!(
                e.outcome,
                RunOutcome::Trashed { .. } | RunOutcome::NativeCommandRan { .. }
            )
        })
}

/// Applies the nesting rules to the eligible items. A plan never holds an
/// item together with one of its descendants (the descendant stays), and
/// never an item that contains a scanned item that is not in the plan,
/// because trashing it would take that item too. Returns the kept items and
/// the paths dropped for containing others.
fn split_ancestors<'a>(
    os: Os,
    all: &[Item],
    mut kept: Vec<&'a Item>,
) -> (Vec<&'a Item>, Vec<String>) {
    use crate::usecases::scan::is_inside;
    let mut dropped = Vec::new();
    loop {
        let before = kept.len();
        let snapshot = kept.clone();
        kept.retain(|a| !snapshot.iter().any(|d| is_inside(os, &a.path, &d.path)));
        let snapshot = kept.clone();
        kept.retain(|a| {
            let others = all.iter().any(|it| {
                is_inside(os, &a.path, &it.path) && !snapshot.iter().any(|k| k.path == it.path)
            });
            if others {
                dropped.push(a.path.clone());
            }
            !others
        });
        if kept.len() == before {
            return (kept, dropped);
        }
    }
}

fn same_path(os: Os, a: &str, b: &str) -> bool {
    if Path::new(a) == Path::new(b) {
        return true;
    }
    if os.case_insensitive() {
        // Windows also accepts `/` for `\\`; macOS paths only use `/`.
        let norm = |s: &str| {
            let s = s.trim_end_matches(['/', '\\']);
            if os == Os::Windows {
                s.replace('/', "\\")
            } else {
                s.to_owned()
            }
        };
        return norm(a).eq_ignore_ascii_case(&norm(b));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{Clock, StateStore};
    use crate::testing::{FAKE_EPOCH, FakeWorld};
    use kitx9_sweep_core::{Bytes, Category, FileIdentity, RuleId};

    fn item(path: &str, risk: Risk, reclaimable: u64) -> Item {
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: reclaimable,
                bytes_reclaimable: reclaimable,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            identity: Some(FileIdentity {
                device: 1,
                inode: 1,
                nlink: 1,
                size: reclaimable,
                mtime: FAKE_EPOCH.plus_hours(-24 * 30),
            }),
            selected: risk.auto_selectable(),
        }
    }

    fn paths(plan: &Plan) -> Vec<&str> {
        plan.items.iter().map(|p| p.item.path.as_str()).collect()
    }

    fn store_scan(w: &FakeWorld, items: Vec<Item>) {
        w.state
            .save_scan(&ScanRecord::new(w.clock.now(), items))
            .unwrap();
    }

    fn selection_world() -> (FakeWorld, Vec<Item>) {
        let w = FakeWorld::new();
        let mut held = item("/home/u/held", Risk::Regenerable, 10);
        held.held_by = vec![kitx9_sweep_core::HeldBy {
            pid: 1,
            name: "x".into(),
        }];
        held.selected = false;
        let mut young = item("/home/u/young", Risk::Regenerable, 10);
        young.cost_key = Some(MIN_AGE_KEY.into());
        young.selected = false;
        let items = vec![
            item("/home/u/a", Risk::Regenerable, 10),
            item("/home/u/docs", Risk::UserData, 30),
            held,
            young,
            item("/home/u/outer", Risk::Regenerable, 10),
            item("/home/u/outer/inner", Risk::Regenerable, 10),
            item("/home/u/.ssh/keys", Risk::Regenerable, 10),
            item("/home/u/p", Risk::Protected, 10),
        ];
        store_scan(&w, items.clone());
        (w, items)
    }

    fn id_of(items: &[Item], path: &str) -> ItemId {
        items.iter().find(|i| i.path == path).unwrap().id.clone()
    }

    #[test]
    fn plan_selected_plans_exactly_the_ticked_items() {
        let (w, items) = selection_world();
        let ids = [
            id_of(&items, "/home/u/docs"),
            id_of(&items, "/home/u/a"),
            id_of(&items, "/home/u/a"),
        ];
        let out = w.engine.plan_selected(&ids).unwrap();
        assert!(out.saved);
        assert_eq!(paths(&out.plan), ["/home/u/a", "/home/u/docs"]);
        assert!(out.plan.items.iter().all(|p| p.item.selected));
        assert_eq!(w.state.load_plan(&out.plan.plan_hash).unwrap(), out.plan);
    }

    #[test]
    fn plan_selected_refuses_naming_every_id_it_will_not_plan() {
        let (w, items) = selection_world();
        let ids = [
            id_of(&items, "/home/u/a"),
            id_of(&items, "/home/u/held"),
            id_of(&items, "/home/u/young"),
            id_of(&items, "/home/u/outer"),
            ItemId("gone".into()),
        ];
        let err = w.engine.plan_selected(&ids).unwrap_err();
        let EngineError::Selection(SelectionError::Rejected { unknown, refused }) = &err else {
            panic!("{err:?}");
        };
        assert_eq!(unknown, &[ItemId("gone".into())]);
        let codes: Vec<(&str, &str)> = refused
            .iter()
            .map(|(id, why)| (id.0.as_str(), why.code()))
            .collect();
        assert_eq!(
            codes,
            [
                (ids[1].0.as_str(), "held"),
                (ids[2].0.as_str(), "min_age"),
                (ids[3].0.as_str(), "contains_others"),
            ]
        );
        assert_eq!(err.code(), kitx9_sweep_core::ErrorCode::EmptySelection);
        let detail = err
            .message_args(kitx9_sweep_core::Lang::En)
            .into_iter()
            .find(|(k, _)| *k == "detail")
            .unwrap()
            .1;
        for id in &ids[1..] {
            assert!(detail.contains(id.0.as_str()), "{detail}");
        }
        assert!(!detail.contains(ids[0].0.as_str()), "{detail}");
        assert!(w.state.list_plans().unwrap().is_empty(), "nothing is saved");
    }

    #[test]
    fn plan_selected_needs_ids_and_a_stored_scan() {
        let w = FakeWorld::new();
        assert!(matches!(
            w.engine.plan_selected(&[ItemId("x".into())]),
            Err(EngineError::Selection(SelectionError::NoScan))
        ));
        let err = w.engine.plan_selected(&[]).unwrap_err();
        assert!(matches!(err, EngineError::Selection(SelectionError::Empty)));
        assert_eq!(err.code(), kitx9_sweep_core::ErrorCode::EmptySelection);
        assert_eq!(
            EngineError::from(SelectionError::NoScan).code(),
            kitx9_sweep_core::ErrorCode::NotFound
        );
    }

    #[test]
    fn selection_exclusions_agree_with_plan_selected() {
        let (w, items) = selection_world();
        let exclusions = w.engine.selection_exclusions(&items).unwrap();
        let codes: Vec<Option<&str>> = exclusions
            .iter()
            .map(|e| e.as_ref().map(Exclusion::code))
            .collect();
        assert_eq!(
            codes,
            [
                None,
                None,
                Some("held"),
                Some("min_age"),
                Some("contains_others"),
                None,
                Some("protected"),
                Some("protected_risk"),
            ]
        );
        for (item, why) in items.iter().zip(&exclusions) {
            let planned = w.engine.plan_selected(std::slice::from_ref(&item.id));
            assert_eq!(planned.is_ok(), why.is_none(), "{}", item.path);
        }
    }

    #[test]
    fn default_risks_exclude_user_data_and_protected() {
        let w = FakeWorld::new();
        let items = [
            item("/home/u/a", Risk::Regenerable, 10),
            item("/home/u/b", Risk::Redownload, 20),
            item("/home/u/c", Risk::UserData, 30),
            item("/home/u/d", Risk::Protected, 40),
        ];
        let out = w.engine.plan_from(&items, &PlanRequest::default()).unwrap();
        assert_eq!(paths(&out.plan), ["/home/u/a", "/home/u/b"]);
        assert!(out.saved && out.shortfall.is_none());
        assert_eq!(out.plan.totals.items, 2);
        assert_eq!(out.plan.expires_at, out.plan.created_at.plus_hours(24));
        assert!(out.plan.verify_hash());
        let stored = w.state.load_plan(&out.plan.plan_hash).unwrap();
        assert_eq!(stored, out.plan);

        let req = PlanRequest {
            risks: vec![Risk::UserData, Risk::Protected],
            ..Default::default()
        };
        let out = w.engine.plan_from(&items, &req).unwrap();
        assert_eq!(
            paths(&out.plan),
            ["/home/u/c"],
            "protected is never planned"
        );
    }

    #[test]
    fn held_and_guard_protected_items_are_never_planned() {
        let w = FakeWorld::new();
        let mut held = item("/home/u/held", Risk::Regenerable, 10);
        held.held_by = vec![kitx9_sweep_core::HeldBy {
            pid: 1,
            name: "x".into(),
        }];
        held.selected = false;
        let items = [
            held,
            item("/home/u/.ssh/keys", Risk::Regenerable, 10),
            item("/home/u/ok", Risk::Regenerable, 10),
        ];
        let out = w.engine.plan_from(&items, &PlanRequest::default()).unwrap();
        assert_eq!(paths(&out.plan), ["/home/u/ok"]);
        // A process that started holding it after the scan counts too.
        w.process.hold("/home/u/ok/x", 9, "late");
        let out = w.engine.plan_from(&items, &PlanRequest::default()).unwrap();
        assert!(out.plan.items.is_empty() && !out.saved);
    }

    #[test]
    fn min_age_unselected_and_filters() {
        let w = FakeWorld::new();
        let mut young = item("/home/u/young", Risk::Regenerable, 100);
        young.cost_key = Some(MIN_AGE_KEY.into());
        young.selected = false;
        let mut partial = item("/home/u/partial", Risk::Regenerable, 100);
        partial.selected = false;
        let mut recent = item("/home/u/recent", Risk::Regenerable, 100);
        recent.identity.as_mut().unwrap().mtime = FAKE_EPOCH.plus_hours(-24);
        let small = item("/home/u/small", Risk::Regenerable, 5);
        let big = item("/home/u/big", Risk::Regenerable, 100);
        let items = [young, partial, recent, small, big];
        let req = PlanRequest {
            min_size: Some(50),
            older_than_days: Some(7),
            ..Default::default()
        };
        let out = w.engine.plan_from(&items, &req).unwrap();
        assert_eq!(paths(&out.plan), ["/home/u/big"]);
    }

    #[test]
    fn free_takes_cheapest_first_and_reports_shortfall() {
        let w = FakeWorld::new();
        let items = [
            item("/home/u/dl-big", Risk::Redownload, 1000),
            item("/home/u/regen-small", Risk::Regenerable, 10),
            item("/home/u/regen-big", Risk::Regenerable, 60),
            item("/home/u/regen-zero", Risk::Regenerable, 0),
        ];
        let req = |free| PlanRequest {
            free_bytes: Some(free),
            ..Default::default()
        };
        let out = w.engine.plan_from(&items, &req(50)).unwrap();
        assert_eq!(paths(&out.plan), ["/home/u/regen-big"]);
        assert_eq!(out.shortfall, None);
        let out = w.engine.plan_from(&items, &req(70)).unwrap();
        assert_eq!(
            paths(&out.plan),
            ["/home/u/regen-big", "/home/u/regen-small"]
        );
        let out = w.engine.plan_from(&items, &req(100)).unwrap();
        assert_eq!(out.plan.items.len(), 3);
        assert_eq!(out.plan.items[2].item.risk, Risk::Redownload);
        let out = w.engine.plan_from(&items, &req(5000)).unwrap();
        assert_eq!(out.shortfall, Some(5000 - 1070));
    }

    #[test]
    fn native_rules_become_native_commands() {
        let w = FakeWorld::new();
        let native = w
            .engine
            .rules()
            .all()
            .iter()
            .find(|r| r.native.is_some())
            .expect("an embedded rule with a native command")
            .clone();
        let mut it = item("/home/u/store", Risk::Redownload, 10);
        it.rule = native.id.clone();
        let out = w.engine.plan_from(&[it], &PlanRequest::default()).unwrap();
        let n = native.native.unwrap();
        assert_eq!(
            out.plan.items[0].action,
            PlanAction::NativeCommand {
                program: n.program,
                args: n.args
            }
        );
        assert!(!out.plan.items[0].action.undoable());
    }

    #[test]
    fn plan_uses_a_fresh_stored_scan_and_rescans_when_stale() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        let out = w.engine.plan(&PlanRequest::default()).unwrap();
        assert_eq!(out.plan.items.len(), 1);
        assert!(w.state.load_latest_scan().unwrap().is_some());
        // Fresh: a new file is not seen.
        w.fs.add_file("/home/u/.cache/go-build/b", 9000);
        w.clock.advance_hours(0);
        let again = w.engine.plan(&PlanRequest::default()).unwrap();
        assert_eq!(again.plan.totals, out.plan.totals);
        // Stale: scanned again.
        w.clock.advance_hours(2);
        let later = w.engine.plan(&PlanRequest::default()).unwrap();
        assert!(later.plan.totals.bytes.bytes_logical > out.plan.totals.bytes.bytes_logical);
    }

    #[test]
    fn explain_reports_rule_risk_and_reasons() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        w.engine.scan_and_save(&ScanRequest::default()).unwrap();
        let path = "/home/u/.cache/go-build";

        let e = w.engine.explain(path).unwrap();
        assert_eq!(e.reasons, [Exclusion::NotInPlan]);
        let id = e.item.as_ref().unwrap().id.0.clone();

        let plan = w.engine.plan(&PlanRequest::default()).unwrap().plan;
        let e = w.engine.explain(&id).unwrap();
        assert_eq!(e.plan_hash, Some(plan.plan_hash.clone()));
        assert!(e.reasons.is_empty());
        assert_eq!(e.item.unwrap().rule, RuleId::new("go.build-cache").unwrap());

        w.process.hold("/home/u/.cache/go-build/a", 3, "go");
        let e = w.engine.explain(&format!("{path}/")).unwrap();
        // The plan still exists, so it is reported in it; a new scan decides held.
        assert!(e.plan_hash.is_some());

        let e = w.engine.explain("/home/u/.ssh/id_ed25519").unwrap();
        assert!(e.item.is_none());
        assert_eq!(e.reasons, [Exclusion::Protected("protect.inside")]);
        assert!(matches!(
            w.engine.explain("/home/u/nothing"),
            Err(EngineError::Port(crate::PortError::NotFound(_)))
        ));
    }

    #[test]
    fn explain_lists_every_exclusion() {
        let w = FakeWorld::new();
        let mut it = item("/home/u/x", Risk::UserData, 10);
        it.cost_key = Some(MIN_AGE_KEY.into());
        it.held_by = vec![kitx9_sweep_core::HeldBy {
            pid: 1,
            name: "p".into(),
        }];
        w.state
            .save_scan(&ScanRecord::new(w.clock.now(), vec![it]))
            .unwrap();
        let e = w.engine.explain("/home/u/x").unwrap();
        assert_eq!(
            e.reasons,
            [Exclusion::Held, Exclusion::MinAge, Exclusion::RiskFilter]
        );
    }

    #[test]
    fn plan_never_holds_an_ancestor_and_its_descendant() {
        let w = FakeWorld::new();
        let items = [
            item("/home/u/.cache/Google", Risk::Regenerable, 4096),
            item(
                "/home/u/.cache/Google/Chrome/Cache",
                Risk::Regenerable,
                12288,
            ),
            item("/home/u/.cache/Googles", Risk::Regenerable, 100),
        ];
        let out = w.engine.plan_from(&items, &PlanRequest::default()).unwrap();
        assert_eq!(
            paths(&out.plan),
            [
                "/home/u/.cache/Google/Chrome/Cache",
                "/home/u/.cache/Googles"
            ]
        );
        assert_eq!(out.plan.totals.bytes.bytes_logical, 12388);
    }

    fn ancestor_world() -> (FakeWorld, Item, Item) {
        let w = FakeWorld::new();
        let parent = item("/home/u/.cache/Google", Risk::Regenerable, 4096);
        let child = item(
            "/home/u/.cache/Google/Chrome/Cache",
            Risk::Regenerable,
            8192,
        );
        (w, parent, child)
    }

    #[test]
    fn ancestor_with_a_deselected_descendant_is_left_out() {
        let (w, parent, mut child) = ancestor_world();
        child.selected = false;
        let out = w
            .engine
            .plan_from(&[parent.clone(), child], &PlanRequest::default())
            .unwrap();
        assert!(out.plan.items.is_empty(), "{:?}", paths(&out.plan));
        // A user_data descendant is not plannable either.
        let child = item("/home/u/.cache/Google/Profile", Risk::UserData, 10);
        let out = w
            .engine
            .plan_from(&[parent, child], &PlanRequest::default())
            .unwrap();
        assert!(out.plan.items.is_empty());
    }

    #[test]
    fn ancestor_with_a_held_descendant_is_left_out() {
        let (w, parent, mut child) = ancestor_world();
        child.held_by = vec![kitx9_sweep_core::HeldBy {
            pid: 7,
            name: "chrome".into(),
        }];
        let out = w
            .engine
            .plan_from(&[parent, child], &PlanRequest::default())
            .unwrap();
        assert!(out.plan.items.is_empty());
    }

    #[test]
    fn ancestor_containing_a_protected_path_is_left_out() {
        let w = FakeWorld::new();
        // `~/.ssh` is protected, so `~/` contains a protected location.
        let home = item("/home/u", Risk::Regenerable, 4096);
        let out = w
            .engine
            .plan_from(&[home], &PlanRequest::default())
            .unwrap();
        assert!(out.plan.items.is_empty());
    }

    #[test]
    fn ancestor_is_kept_when_all_descendants_are_in_the_plan_or_absent() {
        let w = FakeWorld::new();
        let parent = item("/home/u/.cache/Google", Risk::Regenerable, 4096);
        let out = w
            .engine
            .plan_from(&[parent], &PlanRequest::default())
            .unwrap();
        assert_eq!(paths(&out.plan), ["/home/u/.cache/Google"]);
    }

    #[test]
    fn explain_names_the_contained_item_reason() {
        let w = FakeWorld::new();
        let parent = item("/home/u/.cache/Google", Risk::Regenerable, 4096);
        let mut child = item(
            "/home/u/.cache/Google/Chrome/Cache",
            Risk::Regenerable,
            8192,
        );
        child.selected = false;
        let record = kitx9_sweep_core::ScanRecord::new(w.clock.now(), vec![parent, child]);
        w.state.save_scan(&record).unwrap();
        let e = w.engine.explain("/home/u/.cache/Google").unwrap();
        assert_eq!(e.reasons, [Exclusion::ContainsOthers]);
    }

    #[test]
    fn same_path_handles_windows_separators_and_case() {
        assert!(same_path(
            Os::Windows,
            r"C:\Users\Nolan\AppData\Local\Temp\kitx9",
            "c:/users/nolan/appdata/local/temp/kitx9/",
        ));
        assert!(same_path(
            Os::Linux,
            "/home/u/.cache/go-build",
            "/home/u/.cache/go-build/",
        ));
        assert!(!same_path(
            Os::Linux,
            "/home/u/.cache/go-build",
            "/home/u/.cache/Go-Build",
        ));
        assert!(same_path(
            Os::Macos,
            "/Users/u/Library/Caches/Foo",
            "/users/u/library/caches/foo/",
        ));
    }

    #[test]
    fn list_plans_sorts_newest_first_and_tracks_approval() {
        let w = FakeWorld::new();
        let t0 = w.clock.now();

        let p1 = Plan::new(
            Os::Linux,
            t0,
            vec![PlanItem {
                item: item("/home/u/.cache/a", Risk::Regenerable, 1024),
                action: PlanAction::Trash,
            }],
        );
        w.state.save_plan(&p1).unwrap();

        w.clock.advance_hours(2);
        let t1 = w.clock.now();
        let mut est_item = item("/home/u/.cache/b", Risk::Redownload, 4096);
        est_item.bytes.estimate = true;
        let p2 = Plan::new(
            Os::Linux,
            t1,
            vec![PlanItem {
                item: est_item,
                action: PlanAction::Trash,
            }],
        );
        w.state.save_plan(&p2).unwrap();

        let approval = kitx9_sweep_core::Approval::new(
            p1.plan_hash.clone(),
            kitx9_sweep_core::ApprovedBy::Tui,
            t1,
            p1.expires_at,
        );
        w.state.save_approval(&approval).unwrap();

        let list = w.engine.list_plans().unwrap();
        assert_eq!(list.len(), 2);
        // Newest first.
        assert_eq!(list[0].plan_hash, p2.plan_hash);
        assert_eq!(list[0].created_at, t1);
        assert_eq!(list[0].expires_at, p2.expires_at);
        assert_eq!(list[0].items, 1);
        assert_eq!(list[0].bytes_reclaimable, 4096);
        assert!(list[0].estimate);
        assert_eq!(list[0].status, PlanStatus::Pending);

        assert_eq!(list[1].plan_hash, p1.plan_hash);
        assert_eq!(list[1].items, 1);
        assert_eq!(list[1].bytes_reclaimable, 1024);
        assert!(!list[1].estimate);
        assert!(matches!(&list[1].status, PlanStatus::Approved(a) if a.plan_hash == p1.plan_hash));

        assert_eq!(w.engine.load_plan(&p1.plan_hash).unwrap(), p1);
        assert!(matches!(
            w.engine.load_plan(&PlanHash("0".repeat(64))),
            Err(EngineError::Port(crate::PortError::NotFound(_)))
        ));

        // Once the plans expire, status becomes Expired.
        w.clock.advance_hours(24);
        let expired_list = w.engine.list_plans().unwrap();
        assert!(expired_list.iter().all(|s| s.status == PlanStatus::Expired));
    }

    #[test]
    fn list_plans_and_plan_status_cover_all_statuses_and_tamper() {
        // Items of a rule that trashes, at paths that rule targets.
        let item = |name: &str, risk: Risk, size: u64| Item {
            category: Category::AppCache,
            rule: RuleId::new("app-cache.user-apps").unwrap(),
            reason_key: "rule.app-cache.user-apps.reason".into(),
            ..item(&format!("/home/u/.cache/{name}"), risk, size)
        };
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/a", 4096);
        w.fs.add_file("/home/u/.cache/b", 2048);

        // Plan 1: created at T=0, will be applied before expiry.
        let p1 = w
            .engine
            .plan_from(
                &[item("a", Risk::Regenerable, 4096)],
                &PlanRequest::default(),
            )
            .unwrap()
            .plan;
        let approver = crate::testing::FakeApprover::approving(kitx9_sweep_core::ApprovedBy::Gui);
        w.engine.approve(&p1.plan_hash, &approver).unwrap();
        w.engine.apply(&p1.plan_hash).unwrap();

        // Advance 1 hour; Plan 2: created at T=1h, will expire later.
        w.clock.advance_hours(1);
        let p2 = w
            .engine
            .plan_from(
                &[item("b", Risk::Regenerable, 2048)],
                &PlanRequest::default(),
            )
            .unwrap()
            .plan;

        // Advance 25 hours so p1 and p2 are past their 24h expiry.
        w.clock.advance_hours(25);

        // Plan 3: created now, approved (not applied).
        let p3 = w
            .engine
            .plan_from(
                &[item("c", Risk::Regenerable, 1024)],
                &PlanRequest::default(),
            )
            .unwrap()
            .plan;
        w.engine.approve(&p3.plan_hash, &approver).unwrap();

        // Advance 1 hour; Plan 4: newest, pending approval.
        w.clock.advance_hours(1);
        let p4 = w
            .engine
            .plan_from(
                &[item("d", Risk::Regenerable, 512)],
                &PlanRequest::default(),
            )
            .unwrap()
            .plan;

        let listed = w.engine.list_plans().unwrap();
        assert_eq!(listed.len(), 4);
        assert_eq!(listed[0].plan_hash, p4.plan_hash);
        assert_eq!(listed[0].status, PlanStatus::Pending);
        assert_eq!(listed[1].plan_hash, p3.plan_hash);
        assert!(matches!(listed[1].status, PlanStatus::Approved(_)));
        assert_eq!(listed[2].plan_hash, p2.plan_hash);
        assert_eq!(listed[2].status, PlanStatus::Expired);
        assert_eq!(listed[3].plan_hash, p1.plan_hash);
        // Applied stays Applied even after expiry.
        let run_id = w.engine.applied_run(&p1.plan_hash).unwrap().unwrap();
        assert_eq!(listed[3].status, PlanStatus::Applied(run_id));
        assert_eq!(listed[3].status.code(), PlanStatusCode::Applied);

        let loaded = w.engine.load_plan(&p3.plan_hash).unwrap();
        assert_eq!(loaded.plan_hash, p3.plan_hash);
        assert!(matches!(
            w.engine.plan_status(&loaded).unwrap(),
            PlanStatus::Approved(_)
        ));
        let stored = w.engine.stored_plan(&p3.plan_hash).unwrap();
        assert_eq!(stored.plan, loaded);
        assert_eq!(stored.status.code(), PlanStatusCode::Approved);

        // Tampered plan fails hash verification.
        let mut tampered = p4.clone();
        tampered.items[0].item.path.push_str(".tampered");
        w.state.save_plan(&tampered).unwrap();
        assert!(matches!(
            w.engine.load_plan(&p4.plan_hash),
            Err(EngineError::PlanHashMismatch)
        ));
    }

    const ARCHIVES: &str = "/Users/u/Library/Developer/Xcode/Archives";

    /// A macOS world whose Archives folder holds a protected `.env`.
    fn archives_world() -> FakeWorld {
        let w = FakeWorld::macos();
        w.fs.add_file(format!("{ARCHIVES}/x/app.xcarchive"), 5000);
        w.fs.add_file(format!("{ARCHIVES}/x/.env"), 10);
        w
    }

    #[test]
    fn scan_flags_an_item_with_protected_content() {
        let w = archives_world();
        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let archives = items.iter().find(|i| i.path == ARCHIVES).unwrap();
        assert!(archives.contains_protected);
        assert!(!archives.selected);
        assert_eq!(archives.risk, Risk::UserData);
    }

    #[test]
    fn contains_protected_is_never_planned_for_any_risk_filter() {
        let w = archives_world();
        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let all = [
            Risk::Regenerable,
            Risk::Redownload,
            Risk::UserData,
            Risk::Protected,
        ];
        let mut filters: Vec<Vec<Risk>> = vec![vec![], all.to_vec()];
        filters.extend(all.iter().map(|r| vec![*r]));
        for risks in filters {
            let req = PlanRequest {
                risks: risks.clone(),
                ..Default::default()
            };
            let out = w.engine.plan_from(&items, &req).unwrap();
            assert!(
                !paths(&out.plan).contains(&ARCHIVES),
                "planned with risks {risks:?}"
            );
        }
        // Even a user-selected copy (the TUI and desktop tick user_data
        // items) stays out.
        let mut ticked = items.clone();
        for i in &mut ticked {
            i.selected = true;
        }
        let req = PlanRequest {
            risks: all.to_vec(),
            ..Default::default()
        };
        let out = w.engine.plan_from(&ticked, &req).unwrap();
        assert!(!paths(&out.plan).contains(&ARCHIVES));
    }

    #[test]
    fn explain_names_the_protected_content() {
        let w = archives_world();
        w.engine.scan_and_save(&ScanRequest::default()).unwrap();
        let e = w.engine.explain(ARCHIVES).unwrap();
        assert!(e.reasons.contains(&Exclusion::ContainsProtected));
        assert!(!e.reasons.contains(&Exclusion::NotSelected));
        assert_eq!(
            Exclusion::ContainsProtected.message_key(),
            "explain.reason.contains_protected"
        );
        assert_eq!(Exclusion::ContainsProtected.code(), "contains_protected");
    }
}
