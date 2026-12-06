//! Thin Tauri command adapters over `kitx9_sweep_engine` use cases.
//!
//! No business logic lives here: each command delegates to the engine and maps
//! results to JSON output types from `kitx9_sweep_core`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::output::{ErrorView, ExplainView, ItemView, PlanView, ReasonView, ScanView};
use kitx9_sweep_core::{
    ApplyReport, Approval, ApprovedBy, ErrorCode, ItemId, Lang, Plan, PlanHash, Risk, RunEntry,
    RunId, RunStatus, TicketSkipReason, Timestamp, schema_tag,
};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortResult};
use kitx9_sweep_engine::usecases::plan::{Explanation, PlanRequest, PlanStatus};
use kitx9_sweep_engine::usecases::purge::{PurgeReport, PurgeRequest};
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary};
use kitx9_sweep_engine::usecases::scan::ScanRequest;
use kitx9_sweep_engine::usecases::undo::{UndoOutcome, UndoReport};
use kitx9_sweep_engine::{Engine, EngineError, PortError};
use kitx9_sweep_rules::Var;
use serde::Serialize;
use tauri::State;

/// Plan view enriched with desktop-only lifecycle status and home directory
/// for `~` path display. Flattens `PlanView` so all standard plan fields stay
/// at the top level.
#[derive(Debug, Clone, Serialize)]
pub struct DesktopPlanView {
    #[serde(flatten)]
    pub plan: PlanView,
    pub status: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home_dir: Option<String>,
}

fn render_desktop_plan(
    engine: &Engine,
    plan: &Plan,
    status: PlanStatus,
    lang: Lang,
) -> DesktopPlanView {
    DesktopPlanView {
        plan: PlanView::render(plan, None, lang),
        status: status.as_str(),
        home_dir: home_dir_of(engine),
    }
}

/// Shared desktop application state managed by Tauri.
#[derive(Debug, Clone)]
pub struct AppState {
    pub engine: Engine,
    pub lang: Lang,
    pub attempts: ApprovalAttempts,
    pub tray: crate::tray::TrayRefresher,
}

impl AppState {
    pub fn new(engine: Engine, lang: Lang, tray: crate::tray::TrayRefresher) -> Self {
        Self {
            engine,
            lang,
            attempts: ApprovalAttempts::default(),
            tray,
        }
    }
}

/// Wrong confirmation codes allowed per plan before the plan is locked.
pub const MAX_APPROVAL_ATTEMPTS: u8 = 3;

/// In-memory count of wrong confirmation codes per plan hash.
///
/// Lives in the backend so a UI reload cannot reset it; it is deliberately not
/// persisted, so restarting the app clears every lock.
#[derive(Debug, Clone, Default)]
pub struct ApprovalAttempts {
    wrong: Arc<Mutex<HashMap<String, u8>>>,
}

impl ApprovalAttempts {
    /// Plan hashes are lowercase hex; normalize so case or padding cannot
    /// open a second counter for the same plan.
    pub fn normalize(hash: &str) -> String {
        hash.trim().to_ascii_lowercase()
    }

    /// Atomically refuses when the plan is at the limit, otherwise reserves
    /// one attempt. Returns false when the plan is locked.
    fn reserve(&self, key: &str) -> bool {
        let mut map = self.wrong.lock().unwrap_or_else(|e| e.into_inner());
        let n = map.entry(key.to_owned()).or_insert(0);
        if *n >= MAX_APPROVAL_ATTEMPTS {
            return false;
        }
        *n += 1;
        true
    }

    /// Gives a reserved attempt back (the failure was not a wrong code).
    fn release(&self, key: &str) {
        let mut map = self.wrong.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(n) = map.get_mut(key) {
            *n = n.saturating_sub(1);
        }
    }

    fn clear(&self, key: &str) {
        let mut map = self.wrong.lock().unwrap_or_else(|e| e.into_inner());
        map.remove(key);
    }

    pub fn status(&self, hash: &str) -> ApprovalStatus {
        let map = self.wrong.lock().unwrap_or_else(|e| e.into_inner());
        let used = map
            .get(&Self::normalize(hash))
            .copied()
            .unwrap_or(0)
            .min(MAX_APPROVAL_ATTEMPTS);
        ApprovalStatus {
            attempts_left: MAX_APPROVAL_ATTEMPTS - used,
            locked: used >= MAX_APPROVAL_ATTEMPTS,
        }
    }
}

/// How many wrong codes a plan can still take before it is locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalStatus {
    pub attempts_left: u8,
    pub locked: bool,
}

/// Human GUI approver: requires the exact 4-character confirmation code for the
/// plan hash (case-insensitive) and records `ApprovedBy::Gui`.
struct GuiApprover {
    code: String,
}

impl Approver for GuiApprover {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        let entered = self.code.trim().to_ascii_uppercase();
        let expected = plan.plan_hash.confirmation_code();
        if entered.len() != 4 || entered != expected {
            return Ok(ApprovalDecision::Denied);
        }
        Ok(ApprovalDecision::Approved(Approval::new(
            plan.plan_hash.clone(),
            ApprovedBy::Gui,
            now,
            plan.expires_at,
        )))
    }
}

fn map_engine_error(lang: Lang, err: &EngineError) -> ErrorView {
    let detail = err.to_string();
    let command = match err {
        EngineError::NotImplemented(name) => *name,
        _ => "",
    };
    ErrorView::new(
        lang,
        err.code(),
        &[("command", command), ("detail", &detail)],
    )
}

fn spawn_err(lang: Lang, err: tauri::Error) -> ErrorView {
    ErrorView::new(lang, ErrorCode::Internal, &[("detail", &err.to_string())])
}

fn render_explain(explanation: &Explanation, lang: Lang) -> ExplainView {
    ExplainView {
        schema: schema_tag("explain"),
        path: explanation.path.clone(),
        item: explanation.item.as_ref().map(|i| ItemView::render(i, lang)),
        rule: explanation.item.as_ref().map(|i| i.rule.clone()),
        risk: explanation.item.as_ref().map(|i| i.risk),
        in_plan: explanation.plan_hash.is_some(),
        plan_hash: explanation.plan_hash.clone(),
        reasons: explanation
            .reasons
            .iter()
            .map(|r| ReasonView {
                code: r.code().to_owned(),
                message: text(lang, r.message_key()),
            })
            .collect(),
    }
}

pub(crate) fn scan_inner(engine: &Engine, lang: Lang) -> Result<ScanView, ErrorView> {
    let items = engine
        .scan_and_save(&ScanRequest::default())
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(ScanView::render(&items, lang))
}

pub(crate) fn explain_inner(
    engine: &Engine,
    lang: Lang,
    target: &str,
) -> Result<ExplainView, ErrorView> {
    match engine.explain(target) {
        Ok(explanation) => Ok(render_explain(&explanation, lang)),
        Err(EngineError::Port(PortError::NotFound(_))) => {
            let detail = format!("{target}: {}", text(lang, "explain.unknown_path"));
            Err(ErrorView::new(
                lang,
                ErrorCode::NotFound,
                &[("detail", &detail)],
            ))
        }
        Err(e) => Err(map_engine_error(lang, &e)),
    }
}

pub(crate) fn create_plan_inner(
    engine: &Engine,
    lang: Lang,
    item_ids: &[String],
) -> Result<PlanView, ErrorView> {
    if item_ids.is_empty() {
        return Err(ErrorView::new(
            lang,
            ErrorCode::EmptySelection,
            &[("detail", &text(lang, "plan.selection_empty"))],
        ));
    }
    let record = engine
        .ports()
        .state
        .load_latest_scan()
        .map_err(|e| map_engine_error(lang, &EngineError::Port(e)))?
        .ok_or_else(|| {
            ErrorView::new(
                lang,
                ErrorCode::NotFound,
                &[("detail", &text(lang, "plan.no_scan"))],
            )
        })?;
    let wanted: HashSet<&str> = item_ids.iter().map(String::as_str).collect();
    let selected: Vec<_> = record
        .items
        .into_iter()
        .filter(|item| wanted.contains(item.id.0.as_str()))
        .collect();
    if selected.is_empty() {
        return Err(ErrorView::new(
            lang,
            ErrorCode::EmptySelection,
            &[("detail", &text(lang, "plan.selection_stale"))],
        ));
    }
    let request = PlanRequest {
        risks: vec![Risk::Regenerable, Risk::Redownload, Risk::UserData],
        ..PlanRequest::default()
    };
    let outcome = engine
        .plan_from(&selected, &request)
        .map_err(|e| map_engine_error(lang, &e))?;
    if !outcome.saved {
        return Err(ErrorView::new(
            lang,
            ErrorCode::EmptySelection,
            &[("detail", &text(lang, "plan.empty"))],
        ));
    }
    Ok(PlanView::render(&outcome.plan, outcome.shortfall, lang))
}

pub(crate) fn list_plans_inner(
    engine: &Engine,
    lang: Lang,
) -> Result<Vec<DesktopPlanView>, ErrorView> {
    let summaries = engine
        .list_plans()
        .map_err(|e| map_engine_error(lang, &e))?;
    let mut views = Vec::with_capacity(summaries.len());
    for summary in summaries {
        if let Ok(plan) = engine.load_plan(&summary.plan_hash) {
            views.push(render_desktop_plan(engine, &plan, summary.status, lang));
        }
    }
    Ok(views)
}

pub(crate) fn get_plan_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<DesktopPlanView, ErrorView> {
    let plan_hash = PlanHash(hash.to_owned());
    let plan = engine
        .load_plan(&plan_hash)
        .map_err(|e| map_engine_error(lang, &e))?;
    let status = engine
        .plan_status(&plan)
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(render_desktop_plan(engine, &plan, status, lang))
}

pub(crate) fn approve_inner(
    engine: &Engine,
    lang: Lang,
    attempts: &ApprovalAttempts,
    hash: &str,
    code: &str,
) -> Result<Approval, ErrorView> {
    let key = ApprovalAttempts::normalize(hash);
    // Reserve the attempt before asking the engine, so parallel calls cannot
    // all pass the check and get extra guesses.
    if !attempts.reserve(&key) {
        let mut view = ErrorView::new(lang, ErrorCode::ApprovalDenied, &[]);
        view.message = text(lang, "approve.gui_locked");
        return Err(view);
    }
    let approver = GuiApprover {
        code: code.to_owned(),
    };
    match engine.approve(&PlanHash(key.clone()), &approver) {
        Ok(approval) => {
            attempts.clear(&key);
            Ok(approval)
        }
        Err(err) => {
            // Only a wrong code keeps the reserved attempt.
            if !matches!(err, EngineError::ApprovalDenied) {
                attempts.release(&key);
            }
            Err(map_engine_error(lang, &err))
        }
    }
}

pub(crate) fn apply_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<ApplyReport, ErrorView> {
    engine
        .apply(&PlanHash(hash.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))
}

#[derive(Debug, Clone, Serialize)]
pub struct RunSummaryView {
    pub id: RunId,
    pub started_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
    pub plan_hash: PlanHash,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<ApprovedBy>,
    pub items: u64,
    pub freed: u64,
    pub pending_trash: u64,
    pub status: RunStatus,
    pub undone: bool,
}

impl From<RunSummary> for RunSummaryView {
    fn from(s: RunSummary) -> Self {
        Self {
            id: s.id,
            started_at: s.started_at,
            finished_at: s.finished_at,
            plan_hash: s.plan_hash,
            approved_by: s.approved_by,
            items: s.items,
            freed: s.freed,
            pending_trash: s.pending_trash,
            status: s.status,
            undone: s.undone,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RunDetailView {
    pub schema: String,
    #[serde(flatten)]
    pub summary: RunSummaryView,
    pub entries: Vec<RunEntry>,
}

impl From<RunDetail> for RunDetailView {
    fn from(d: RunDetail) -> Self {
        Self {
            schema: schema_tag("run-detail"),
            summary: RunSummaryView::from(d.summary),
            entries: d.entries,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
pub enum UndoOutcomeView {
    Restored,
    AlreadyRestored,
    Gone,
    NotUndoable,
    NothingToUndo,
    Skipped { reason: TicketSkipReason },
    Failed { detail: String },
}

#[derive(Debug, Clone, Serialize)]
pub struct UndoEntryView {
    pub item_id: ItemId,
    pub path: String,
    #[serde(flatten)]
    pub outcome: UndoOutcomeView,
}

#[derive(Debug, Clone, Serialize)]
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

impl From<UndoReport> for UndoReportView {
    fn from(report: UndoReport) -> Self {
        let entries = report
            .entries
            .into_iter()
            .map(|e| UndoEntryView {
                item_id: e.item_id,
                path: e.path,
                outcome: match e.outcome {
                    UndoOutcome::Restored => UndoOutcomeView::Restored,
                    UndoOutcome::AlreadyRestored => UndoOutcomeView::AlreadyRestored,
                    UndoOutcome::Skipped { reason } => UndoOutcomeView::Skipped { reason },
                    UndoOutcome::Gone => UndoOutcomeView::Gone,
                    UndoOutcome::NotUndoable => UndoOutcomeView::NotUndoable,
                    UndoOutcome::NothingToUndo => UndoOutcomeView::NothingToUndo,
                    UndoOutcome::Failed { detail } => UndoOutcomeView::Failed { detail },
                },
            })
            .collect();
        Self {
            schema: schema_tag("undo"),
            run_id: report.run_id,
            status: report.status,
            restored_count: report.restored_count,
            gone_count: report.gone_count,
            not_undoable_count: report.not_undoable_count,
            skipped_count: report.skipped_count,
            failed_count: report.failed_count,
            entries,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeReportView {
    pub schema: String,
    pub purged_items: u64,
    pub freed_bytes: u64,
    pub skipped_young: u64,
    pub skipped_identity: u64,
    pub gone: u64,
}

impl From<PurgeReport> for PurgeReportView {
    fn from(r: PurgeReport) -> Self {
        Self {
            schema: schema_tag("purge"),
            purged_items: r.purged_items,
            freed_bytes: r.freed_bytes,
            skipped_young: r.skipped_young,
            skipped_identity: r.skipped_identity,
            gone: r.gone,
        }
    }
}

pub(crate) fn runs_inner(engine: &Engine, lang: Lang) -> Result<Vec<RunSummaryView>, ErrorView> {
    let summaries = engine.list_runs().map_err(|e| map_engine_error(lang, &e))?;
    Ok(summaries.into_iter().map(RunSummaryView::from).collect())
}

pub(crate) fn run_detail_inner(
    engine: &Engine,
    lang: Lang,
    run_id: &str,
) -> Result<RunDetailView, ErrorView> {
    let detail = engine
        .show_run(&RunId(run_id.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(RunDetailView::from(detail))
}

pub(crate) fn undo_inner(
    engine: &Engine,
    lang: Lang,
    run_id: &str,
) -> Result<UndoReportView, ErrorView> {
    let report = engine
        .undo(&RunId(run_id.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(UndoReportView::from(report))
}

pub(crate) fn purge_inner(engine: &Engine, lang: Lang) -> Result<PurgeReportView, ErrorView> {
    let report = engine
        .purge(&PurgeRequest::default())
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(PurgeReportView::from(report))
}

#[tauri::command]
pub fn get_language(state: State<'_, AppState>) -> Lang {
    state.lang
}

/// The user's home directory, for `~` path display. `None` when unknown.
fn home_dir_of(engine: &Engine) -> Option<String> {
    engine
        .vars()
        .get(Var::Home)
        .and_then(|p| p.to_str())
        .map(str::to_owned)
}

#[tauri::command]
pub fn get_home_dir(state: State<'_, AppState>) -> Option<String> {
    home_dir_of(&state.engine)
}

#[tauri::command]
pub async fn scan(state: State<'_, AppState>) -> Result<ScanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || scan_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn explain(state: State<'_, AppState>, target: String) -> Result<ExplainView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || explain_inner(&engine, lang, &target))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn create_plan(
    state: State<'_, AppState>,
    item_ids: Vec<String>,
) -> Result<PlanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    let tray = state.tray.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || create_plan_inner(&engine, lang, &item_ids))
            .await
            .map_err(|e| spawn_err(lang, e))?;
    if let Ok(ref plan) = result {
        tray.mark_seen(plan.plan_hash.clone());
        tray.refresh();
    }
    result
}

#[tauri::command]
pub async fn list_plans(state: State<'_, AppState>) -> Result<Vec<DesktopPlanView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || list_plans_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn get_plan(
    state: State<'_, AppState>,
    hash: String,
) -> Result<DesktopPlanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || get_plan_inner(&engine, lang, &hash))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn approve(
    state: State<'_, AppState>,
    hash: String,
    code: String,
) -> Result<Approval, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    let attempts = state.attempts.clone();
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        approve_inner(&engine, lang, &attempts, &hash, &code)
    })
    .await
    .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

#[tauri::command]
pub fn approval_status(state: State<'_, AppState>, hash: String) -> ApprovalStatus {
    state.attempts.status(&hash)
}

#[tauri::command]
pub async fn apply(state: State<'_, AppState>, hash: String) -> Result<ApplyReport, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || apply_inner(&engine, lang, &hash))
        .await
        .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

#[tauri::command]
pub async fn runs(state: State<'_, AppState>) -> Result<Vec<RunSummaryView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || runs_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn run_detail(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<RunDetailView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || run_detail_inner(&engine, lang, &run_id))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn undo(state: State<'_, AppState>, run_id: String) -> Result<UndoReportView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || undo_inner(&engine, lang, &run_id))
        .await
        .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

#[tauri::command]
pub async fn purge(state: State<'_, AppState>) -> Result<PurgeReportView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || purge_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use kitx9_sweep_core::Os;
    use kitx9_sweep_engine::testing::FakeWorld;
    use kitx9_sweep_rules::{PathVars, RuleSet, Var};

    use super::*;

    fn test_rules() -> RuleSet {
        let src = r#"
[[rule]]
id = "go.build-cache"
category = "go"
risk = "regenerable"
scope = "global"
reason_key = "rule.go.build-cache.reason"
cost_key = "rule.go.build-cache.cost"
paths.macos = ["{cache}/go-build"]
paths.linux = ["{cache}/go-build"]
paths.windows = ["{cache}/go-build"]

[[rule]]
id = "downloads.old"
category = "downloads"
risk = "user-data"
scope = "global"
reason_key = "rule.downloads.old.reason"
cost_key = "rule.downloads.old.cost"
paths.macos = ["{home}/Downloads/archive"]
paths.linux = ["{home}/Downloads/archive"]
paths.windows = ["{home}/Downloads/archive"]
"#;
        RuleSet::from_sources([("test.toml", src)]).expect("valid test rules")
    }

    fn test_world() -> (FakeWorld, Engine) {
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp");
        let world = FakeWorld::with(vars, test_rules());
        world.fs.add_dir("/home/u/.cache/go-build");
        world.fs.add_file("/home/u/.cache/go-build/a.obj", 4096);
        world.fs.add_dir("/home/u/Downloads/archive");
        world.fs.add_file("/home/u/Downloads/archive/old.zip", 8192);
        let engine = world.engine.clone();
        (world, engine)
    }

    fn json_keys(value: &serde_json::Value) -> BTreeSet<String> {
        value
            .as_object()
            .expect("JSON object")
            .keys()
            .cloned()
            .collect()
    }

    #[test]
    fn scan_returns_localized_items() {
        let (_world, engine) = test_world();
        let en = scan_inner(&engine, Lang::En).expect("scan en");
        let vi = scan_inner(&engine, Lang::Vi).expect("scan vi");
        assert_eq!(en.items.len(), 2);
        assert_eq!(en.totals.items, 2);
        assert_eq!(en.totals.bytes.bytes_reclaimable, 4096 + 8192);
        let go_en = en
            .items
            .iter()
            .find(|i| i.rule.as_str() == "go.build-cache")
            .unwrap();
        let go_vi = vi
            .items
            .iter()
            .find(|i| i.rule.as_str() == "go.build-cache")
            .unwrap();
        assert!(go_en.selected);
        assert_eq!(go_en.reason, text(Lang::En, "rule.go.build-cache.reason"));
        assert_eq!(go_vi.reason, text(Lang::Vi, "rule.go.build-cache.reason"));
        let dl_en = en
            .items
            .iter()
            .find(|i| i.rule.as_str() == "downloads.old")
            .unwrap();
        assert!(!dl_en.selected);
    }

    #[test]
    fn explain_handles_scanned_and_unknown_paths() {
        let (_world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let target_id = scanned.items[0].id.0.clone();

        let explained = explain_inner(&engine, Lang::En, &target_id).expect("explain item");
        assert_eq!(explained.path, scanned.items[0].path);
        assert!(explained.item.is_some());
        assert!(!explained.in_plan);

        let missing = explain_inner(&engine, Lang::En, "/no/such/path").unwrap_err();
        assert_eq!(missing.code, ErrorCode::NotFound);
    }

    #[test]
    fn create_plan_from_selected_ids_including_user_data() {
        let (_world, engine) = test_world();
        let no_scan_err = create_plan_inner(&engine, Lang::En, &["any".into()]).unwrap_err();
        assert_eq!(no_scan_err.code, ErrorCode::NotFound);
        assert!(
            no_scan_err
                .message
                .contains(&text(Lang::En, "plan.no_scan"))
        );

        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids: Vec<String> = scanned.items.iter().map(|i| i.id.0.clone()).collect();

        let empty_err = create_plan_inner(&engine, Lang::En, &[]).unwrap_err();
        assert_eq!(empty_err.code, ErrorCode::EmptySelection);
        assert!(
            empty_err
                .message
                .contains(&text(Lang::En, "plan.selection_empty"))
        );

        let stale_err =
            create_plan_inner(&engine, Lang::Vi, &["stale-item-id".into()]).unwrap_err();
        assert_eq!(stale_err.code, ErrorCode::EmptySelection);
        assert!(
            stale_err
                .message
                .contains(&text(Lang::Vi, "plan.selection_stale"))
        );

        let plan = create_plan_inner(&engine, Lang::En, &ids).expect("create plan");
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.confirmation_code.len(), 4);

        let fetched = get_plan_inner(&engine, Lang::En, plan.plan_hash.as_str()).expect("get plan");
        assert_eq!(fetched.plan.plan_hash, plan.plan_hash);
        assert_eq!(fetched.status, "pending");
        assert_eq!(fetched.home_dir.as_deref(), Some("/home/u"));

        let listed = list_plans_inner(&engine, Lang::En).expect("list plans");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].plan.plan_hash, plan.plan_hash);
        assert_eq!(listed[0].status, "pending");
    }

    #[test]
    fn list_and_get_plans_reflect_status_transitions() {
        let (world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let go_id = scanned
            .items
            .iter()
            .find(|i| i.rule.as_str() == "go.build-cache")
            .unwrap()
            .id
            .0
            .clone();
        let dl_id = scanned
            .items
            .iter()
            .find(|i| i.rule.as_str() == "downloads.old")
            .unwrap()
            .id
            .0
            .clone();

        let p1 = create_plan_inner(&engine, Lang::En, &[go_id]).unwrap();
        assert_eq!(
            get_plan_inner(&engine, Lang::En, p1.plan_hash.as_str())
                .unwrap()
                .status,
            "pending"
        );
        let attempts = ApprovalAttempts::default();
        approve_inner(
            &engine,
            Lang::En,
            &attempts,
            p1.plan_hash.as_str(),
            &p1.confirmation_code,
        )
        .unwrap();
        assert_eq!(
            get_plan_inner(&engine, Lang::En, p1.plan_hash.as_str())
                .unwrap()
                .status,
            "approved"
        );
        apply_inner(&engine, Lang::En, p1.plan_hash.as_str()).unwrap();
        assert_eq!(
            get_plan_inner(&engine, Lang::En, p1.plan_hash.as_str())
                .unwrap()
                .status,
            "applied"
        );

        // Create a second plan and let it expire.
        world.clock.advance_hours(1);
        let p2 = create_plan_inner(&engine, Lang::En, &[dl_id]).unwrap();
        world.clock.advance_hours(25);

        let listed = list_plans_inner(&engine, Lang::En).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].plan.plan_hash, p2.plan_hash);
        assert_eq!(listed[0].status, "expired");
        assert_eq!(listed[1].plan.plan_hash, p1.plan_hash);
        assert_eq!(listed[1].status, "applied");
    }

    #[test]
    fn approve_requires_confirmation_code_and_records_gui() {
        let (_world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        let attempts = ApprovalAttempts::default();

        let empty_code =
            approve_inner(&engine, Lang::En, &attempts, plan.plan_hash.as_str(), "").unwrap_err();
        assert_eq!(empty_code.code, ErrorCode::ApprovalDenied);

        let wrong_code = approve_inner(
            &engine,
            Lang::En,
            &attempts,
            plan.plan_hash.as_str(),
            "ZZZZ",
        )
        .unwrap_err();
        assert_eq!(wrong_code.code, ErrorCode::ApprovalDenied);

        let approval = approve_inner(
            &engine,
            Lang::En,
            &attempts,
            plan.plan_hash.as_str(),
            &plan.confirmation_code.to_lowercase(),
        )
        .expect("approve with code");
        assert_eq!(approval.by, ApprovedBy::Gui);
        assert_eq!(approval.plan_hash, plan.plan_hash);

        let report = apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).expect("apply");
        assert!(!report.run_id.0.is_empty());

        let all_runs = runs_inner(&engine, Lang::En).expect("runs");
        assert_eq!(all_runs.len(), 1);
        assert_eq!(all_runs[0].id, report.run_id);
    }

    fn fresh_plan(engine: &Engine) -> PlanView {
        let scanned = scan_inner(engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        create_plan_inner(engine, Lang::En, &ids).unwrap()
    }

    #[test]
    fn wrong_code_records_nothing() {
        let (_world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let attempts = ApprovalAttempts::default();
        let err = approve_inner(
            &engine,
            Lang::En,
            &attempts,
            plan.plan_hash.as_str(),
            "ZZZZ",
        )
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::ApprovalDenied);
        assert!(
            engine
                .ports()
                .state
                .load_approval(&plan.plan_hash)
                .ok()
                .flatten()
                .is_none()
        );
        assert_eq!(attempts.status(plan.plan_hash.as_str()).attempts_left, 2);
    }

    #[test]
    fn locks_after_three_wrong_codes_even_with_right_code() {
        let (_world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let attempts = ApprovalAttempts::default();
        let hash = plan.plan_hash.as_str();
        for _ in 0..MAX_APPROVAL_ATTEMPTS {
            assert!(!attempts.status(hash).locked);
            approve_inner(&engine, Lang::En, &attempts, hash, "ZZZZ").unwrap_err();
        }
        assert!(attempts.status(hash).locked);
        let err =
            approve_inner(&engine, Lang::En, &attempts, hash, &plan.confirmation_code).unwrap_err();
        assert_eq!(err.message, text(Lang::En, "approve.gui_locked"));
        assert!(
            engine
                .ports()
                .state
                .load_approval(&plan.plan_hash)
                .ok()
                .flatten()
                .is_none()
        );
        // Another plan is unaffected.
        assert!(!attempts.status("other-hash").locked);
    }

    #[test]
    fn parallel_wrong_codes_get_at_most_three_attempts() {
        let (_world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let attempts = ApprovalAttempts::default();
        let hash = plan.plan_hash.as_str().to_owned();
        let locked_msg = text(Lang::En, "approve.gui_locked");
        let reached_engine = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..16)
                .map(|i| {
                    let (engine, attempts, hash) = (&engine, &attempts, &hash);
                    // Vary case so a differently formatted hash shares the counter.
                    let h = if i % 2 == 0 {
                        hash.to_uppercase()
                    } else {
                        hash.clone()
                    };
                    scope.spawn(move || approve_inner(engine, Lang::En, attempts, &h, "ZZZZ"))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap().unwrap_err())
                .filter(|e| e.message != locked_msg)
                .count()
        });
        assert!(reached_engine <= usize::from(MAX_APPROVAL_ATTEMPTS));
        assert!(attempts.status(&hash).locked);
        assert!(
            engine
                .ports()
                .state
                .load_approval(&plan.plan_hash)
                .ok()
                .flatten()
                .is_none()
        );
    }

    #[test]
    fn expired_or_unknown_plan_does_not_burn_attempts() {
        let (_world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let unknown = "0".repeat(64);
        approve_inner(&engine, Lang::En, &attempts, &unknown, "ZZZZ").unwrap_err();
        assert_eq!(
            attempts.status(&unknown).attempts_left,
            MAX_APPROVAL_ATTEMPTS
        );
    }

    #[test]
    fn correct_code_records_gui_approval() {
        let (_world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let attempts = ApprovalAttempts::default();
        let approval = approve_inner(
            &engine,
            Lang::En,
            &attempts,
            plan.plan_hash.as_str(),
            &plan.confirmation_code,
        )
        .unwrap();
        assert_eq!(approval.by, ApprovedBy::Gui);
        let stored = engine
            .ports()
            .state
            .load_approval(&plan.plan_hash)
            .unwrap()
            .expect("stored approval");
        assert_eq!(stored.by, ApprovedBy::Gui);
    }

    #[test]
    fn run_detail_and_undo_round_trip() {
        let (_world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        approve_inner(
            &engine,
            Lang::En,
            &ApprovalAttempts::default(),
            plan.plan_hash.as_str(),
            &plan.confirmation_code,
        )
        .unwrap();
        let report = apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).unwrap();

        let runs = runs_inner(&engine, Lang::En).expect("runs");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].id, report.run_id);
        assert_eq!(runs[0].approved_by, Some(ApprovedBy::Gui));
        assert_eq!(runs[0].items, 1);
        assert_eq!(runs[0].pending_trash, 4096);
        assert!(!runs[0].undone);

        let detail = run_detail_inner(&engine, Lang::En, &report.run_id.0).expect("run detail");
        assert_eq!(detail.summary.id, report.run_id);
        assert_eq!(detail.entries.len(), 1);

        let missing_detail = run_detail_inner(&engine, Lang::En, "missing").unwrap_err();
        assert_eq!(missing_detail.code, ErrorCode::NotFound);

        let undo_report = undo_inner(&engine, Lang::En, &report.run_id.0).expect("undo");
        assert_eq!(undo_report.run_id, report.run_id);
        assert_eq!(undo_report.status, RunStatus::Undone);
        assert_eq!(undo_report.restored_count, 1);
        assert_eq!(undo_report.gone_count, 0);
        assert_eq!(undo_report.not_undoable_count, 0);
        assert_eq!(undo_report.failed_count, 0);
        assert_eq!(undo_report.entries.len(), 1);

        let runs_after = runs_inner(&engine, Lang::En).expect("runs after undo");
        assert!(runs_after[0].undone);
        assert_eq!(runs_after[0].pending_trash, 0);

        let missing_undo = undo_inner(&engine, Lang::En, "missing").unwrap_err();
        assert_eq!(missing_undo.code, ErrorCode::NotFound);
    }

    #[test]
    fn purge_never_deletes_items_younger_than_retention() {
        let (world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        approve_inner(
            &engine,
            Lang::En,
            &ApprovalAttempts::default(),
            plan.plan_hash.as_str(),
            &plan.confirmation_code,
        )
        .unwrap();
        apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).unwrap();

        // Young item is never deleted under default 72h retention.
        let young = purge_inner(&engine, Lang::En).expect("purge young");
        assert_eq!(young.purged_items, 0);
        assert_eq!(young.freed_bytes, 0);
        assert_eq!(young.skipped_young, 1);
        assert_eq!(world.trash.tickets().len(), 1);
        assert!(world.trash.purged().is_empty());

        // Still skipped just before the 72h mark.
        world.clock.advance_hours(71);
        let still_young = purge_inner(&engine, Lang::En).expect("purge at 71h");
        assert_eq!(still_young.purged_items, 0);
        assert_eq!(still_young.freed_bytes, 0);
        assert_eq!(still_young.skipped_young, 1);
        assert_eq!(world.trash.tickets().len(), 1);

        // Advancing past 72h retention makes it eligible.
        world.clock.advance_hours(2);
        let aged = purge_inner(&engine, Lang::En).expect("purge aged");
        assert_eq!(aged.purged_items, 1);
        assert_eq!(aged.freed_bytes, 4096);
        assert_eq!(aged.skipped_young, 0);
        assert!(world.trash.tickets().is_empty());
    }

    #[test]
    fn ipc_json_shapes() {
        let (_world, engine) = test_world();

        let lang_en = serde_json::to_value(Lang::En).unwrap();
        assert_eq!(lang_en, serde_json::json!("en"));
        let lang_vi = serde_json::to_value(Lang::Vi).unwrap();
        assert_eq!(lang_vi, serde_json::json!("vi"));

        let scan_view = scan_inner(&engine, Lang::En).unwrap();
        let scan_json = serde_json::to_value(&scan_view).unwrap();
        assert_eq!(
            json_keys(&scan_json),
            BTreeSet::from(["schema".into(), "items".into(), "totals".into()])
        );
        assert_eq!(
            json_keys(&scan_json["totals"]),
            BTreeSet::from([
                "items".into(),
                "bytes_logical".into(),
                "bytes_reclaimable".into(),
                "estimate".into(),
            ])
        );
        assert_eq!(
            json_keys(&scan_json["items"][0]),
            BTreeSet::from([
                "schema".into(),
                "id".into(),
                "path".into(),
                "category".into(),
                "risk".into(),
                "bytes_logical".into(),
                "bytes_reclaimable".into(),
                "estimate".into(),
                "reason".into(),
                "cost".into(),
                "rule".into(),
                "held_by".into(),
                "contains_protected".into(),
                "selected".into(),
            ])
        );

        let explain_view = explain_inner(&engine, Lang::En, &scan_view.items[0].id.0).unwrap();
        let explain_json = serde_json::to_value(&explain_view).unwrap();
        assert_eq!(
            json_keys(&explain_json),
            BTreeSet::from([
                "schema".into(),
                "path".into(),
                "item".into(),
                "rule".into(),
                "risk".into(),
                "in_plan".into(),
                "reasons".into(),
            ])
        );

        let ids = vec![scan_view.items[0].id.0.clone()];
        let plan_view = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        let plan_json = serde_json::to_value(&plan_view).unwrap();
        assert_eq!(
            json_keys(&plan_json),
            BTreeSet::from([
                "schema".into(),
                "plan_hash".into(),
                "confirmation_code".into(),
                "created_at".into(),
                "expires_at".into(),
                "items".into(),
                "totals".into(),
            ])
        );

        let desktop_plan = get_plan_inner(&engine, Lang::En, plan_view.plan_hash.as_str()).unwrap();
        let desktop_plan_json = serde_json::to_value(&desktop_plan).unwrap();
        assert_eq!(
            json_keys(&desktop_plan_json),
            BTreeSet::from([
                "schema".into(),
                "plan_hash".into(),
                "confirmation_code".into(),
                "created_at".into(),
                "expires_at".into(),
                "items".into(),
                "totals".into(),
                "status".into(),
                "home_dir".into(),
            ])
        );
        assert_eq!(
            json_keys(&desktop_plan_json["items"][0]),
            BTreeSet::from([
                "schema".into(),
                "id".into(),
                "path".into(),
                "category".into(),
                "risk".into(),
                "bytes_logical".into(),
                "bytes_reclaimable".into(),
                "estimate".into(),
                "reason".into(),
                "cost".into(),
                "rule".into(),
                "held_by".into(),
                "contains_protected".into(),
                "selected".into(),
                "action".into(),
                "undoable".into(),
            ])
        );
        let listed_plans = list_plans_inner(&engine, Lang::En).unwrap();
        let listed_plan_json = serde_json::to_value(&listed_plans[0]).unwrap();
        assert_eq!(json_keys(&listed_plan_json), json_keys(&desktop_plan_json));

        let attempts = ApprovalAttempts::default();
        let status_json =
            serde_json::to_value(attempts.status(plan_view.plan_hash.as_str())).unwrap();
        assert_eq!(
            json_keys(&status_json),
            BTreeSet::from(["attempts_left".into(), "locked".into()])
        );

        let approval = approve_inner(
            &engine,
            Lang::En,
            &attempts,
            plan_view.plan_hash.as_str(),
            &plan_view.confirmation_code,
        )
        .unwrap();
        let approval_json = serde_json::to_value(&approval).unwrap();
        assert_eq!(
            json_keys(&approval_json),
            BTreeSet::from([
                "schema".into(),
                "plan_hash".into(),
                "by".into(),
                "at".into(),
                "expires_at".into(),
            ])
        );

        let apply_report = apply_inner(&engine, Lang::En, plan_view.plan_hash.as_str()).unwrap();
        let apply_json = serde_json::to_value(&apply_report).unwrap();
        assert_eq!(
            json_keys(&apply_json),
            BTreeSet::from([
                "schema".into(),
                "run_id".into(),
                "status".into(),
                "freed_now".into(),
                "pending_trash".into(),
                "skipped".into(),
            ])
        );

        let run_list = runs_inner(&engine, Lang::En).unwrap();
        let run_json = serde_json::to_value(&run_list[0]).unwrap();
        assert_eq!(
            json_keys(&run_json),
            BTreeSet::from([
                "id".into(),
                "started_at".into(),
                "finished_at".into(),
                "plan_hash".into(),
                "approved_by".into(),
                "items".into(),
                "freed".into(),
                "pending_trash".into(),
                "status".into(),
                "undone".into(),
            ])
        );

        let detail_view = run_detail_inner(&engine, Lang::En, &run_list[0].id.0).unwrap();
        let detail_json = serde_json::to_value(&detail_view).unwrap();
        assert_eq!(
            json_keys(&detail_json),
            BTreeSet::from([
                "schema".into(),
                "id".into(),
                "started_at".into(),
                "finished_at".into(),
                "plan_hash".into(),
                "approved_by".into(),
                "items".into(),
                "freed".into(),
                "pending_trash".into(),
                "status".into(),
                "undone".into(),
                "entries".into(),
            ])
        );

        let purge_view = purge_inner(&engine, Lang::En).unwrap();
        let purge_json = serde_json::to_value(&purge_view).unwrap();
        assert_eq!(
            json_keys(&purge_json),
            BTreeSet::from([
                "schema".into(),
                "purged_items".into(),
                "freed_bytes".into(),
                "skipped_young".into(),
                "skipped_identity".into(),
                "gone".into(),
            ])
        );

        let undo_view = undo_inner(&engine, Lang::En, &run_list[0].id.0).unwrap();
        let undo_json = serde_json::to_value(&undo_view).unwrap();
        assert_eq!(
            json_keys(&undo_json),
            BTreeSet::from([
                "schema".into(),
                "run_id".into(),
                "status".into(),
                "restored_count".into(),
                "gone_count".into(),
                "not_undoable_count".into(),
                "skipped_count".into(),
                "failed_count".into(),
                "entries".into(),
            ])
        );
        assert_eq!(
            json_keys(&undo_json["entries"][0]),
            BTreeSet::from(["item_id".into(), "path".into(), "outcome".into()])
        );

        let err_view = ErrorView::new(Lang::En, ErrorCode::NotImplemented, &[("command", "undo")]);
        let err_json = serde_json::to_value(&err_view).unwrap();
        assert_eq!(
            json_keys(&err_json),
            BTreeSet::from([
                "schema".into(),
                "code".into(),
                "exit_code".into(),
                "message".into(),
            ])
        );
    }
}
