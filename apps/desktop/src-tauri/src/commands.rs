//! Thin Tauri command adapters over `kitx9_sweep_engine` use cases.
//!
//! No business logic lives here: each command delegates to the engine and maps
//! results to JSON output types from `kitx9_sweep_core`.

use kitx9_sweep_core::i18n::{LangSource, text};

use crate::lang::{DesktopSettings, SharedLang};
use kitx9_sweep_core::output::{
    CleanResultView, DiskSpaceView, DoctorView, ErrorView, Excluded, ExplainView, OverviewView,
    PlanView, PolicyStateView, PurgeReportView, RunDetailView, RunsView, ScanProgress, ScanView,
    UndoReportView,
};
use kitx9_sweep_core::{
    ApplyReport, Approval, ApprovedBy, ErrorCode, HumanSurface, ItemId, Lang, PendingApproval,
    Plan, PlanHash, Policy, PolicyGapView, PolicySettings, RunId, Timestamp, UserSettings,
};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PolicyDecision, PortResult};
use kitx9_sweep_engine::usecases::apply::ApplyOutcome;
use kitx9_sweep_engine::usecases::attempts::ApprovalAttempts;
use kitx9_sweep_engine::usecases::plan::PlanStatus;
use kitx9_sweep_engine::usecases::purge::PurgeRequest;
use kitx9_sweep_engine::usecases::scan::ScanRequest;
use kitx9_sweep_engine::{Config, Engine, EngineError, PortError};
use kitx9_sweep_rules::Var;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;

fn render_desktop_plan(engine: &Engine, plan: &Plan, status: &PlanStatus, lang: Lang) -> PlanView {
    PlanView::render(plan, None, lang).with_status(status.code(), home_dir_of(engine))
}

/// Shared desktop application state managed by Tauri.
#[derive(Debug, Clone)]
pub struct AppState {
    pub engine: Engine,
    pub lang: SharedLang,
    /// Where the startup `lang` came from, for the doctor report.
    pub lang_source: LangSource,
    /// The engine's wrong-code count. It lives in the backend so a UI reload
    /// cannot reset it; restarting the app clears every lock.
    pub attempts: ApprovalAttempts,
    pub tray: crate::tray::TrayRefresher,
}

impl AppState {
    pub fn new(engine: Engine, lang: SharedLang, tray: crate::tray::TrayRefresher) -> Self {
        Self {
            engine,
            lang,
            lang_source: LangSource::Default,
            attempts: ApprovalAttempts::default(),
            tray,
        }
    }

    pub fn with_lang_source(mut self, source: LangSource) -> Self {
        self.lang_source = source;
        self
    }
}

/// How many wrong codes a plan can still take before it is locked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApprovalStatus {
    pub attempts_left: u8,
    pub locked: bool,
}

fn approval_status_of(attempts: &ApprovalAttempts, hash: &str) -> ApprovalStatus {
    let s = attempts.status(hash);
    ApprovalStatus {
        attempts_left: s.attempts_left,
        locked: s.locked,
    }
}

/// What `apply` returns: the run report, or the `pending@1` document while
/// the plan waits for approval. Waiting is not an error, so the UI shows it
/// as "waiting for approval".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ApplyResult {
    Applied(ApplyReport),
    Pending(PendingApproval),
}

/// Human GUI approver: requires the exact 4-character confirmation code for the
/// plan hash (case-insensitive) and records `ApprovedBy::Gui`.
struct GuiApprover {
    code: String,
}

impl Approver for GuiApprover {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        if !plan.plan_hash.matches_code(&self.code) {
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

/// What the Settings page asks the policy to allow. Times are Unix
/// milliseconds; the page computes an expiry once and sends the same value for
/// the preview and for the save.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct PolicySettingsInput {
    pub enabled: bool,
    #[serde(default)]
    pub allow_user_data: bool,
    #[serde(default)]
    pub allow_native_commands: bool,
    #[serde(default)]
    pub max_bytes: Option<u64>,
    #[serde(default)]
    pub expires_at: Option<i64>,
}

impl From<PolicySettingsInput> for PolicySettings {
    fn from(i: PolicySettingsInput) -> Self {
        PolicySettings {
            enabled: i.enabled,
            expires_at: i.expires_at.map(Timestamp::from_unix_ms),
            allow_user_data: i.allow_user_data,
            allow_native_commands: i.allow_native_commands,
            max_bytes: i.max_bytes,
        }
    }
}

/// A policy change computed but not made: the document, the one it replaces,
/// whether it widens (so needs the code) and the 4-character code to type.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PolicyProposalView {
    pub policy: Policy,
    pub current: Option<Policy>,
    pub widens: bool,
    pub code: String,
}

/// Human GUI approver for turning on or widening auto-approve: requires the
/// code shown by `propose_policy` for exactly this document.
struct GuiPolicyApprover {
    code: String,
}

impl Approver for GuiPolicyApprover {
    fn request(&self, _plan: &Plan, _now: Timestamp) -> PortResult<ApprovalDecision> {
        Ok(ApprovalDecision::Denied)
    }

    fn request_policy(
        &self,
        policy: &Policy,
        _current: Option<&Policy>,
        _now: Timestamp,
    ) -> PortResult<PolicyDecision> {
        if policy.matches_code(&self.code) {
            Ok(PolicyDecision::Approved(policy.hash()))
        } else {
            Ok(PolicyDecision::Denied)
        }
    }
}

pub(crate) fn map_engine_error(lang: Lang, err: &EngineError) -> ErrorView {
    err.view(lang)
}

fn spawn_err(lang: Lang, err: tauri::Error) -> ErrorView {
    ErrorView::new(lang, ErrorCode::Internal, &[("detail", &err.to_string())])
}

pub(crate) fn scan_inner(engine: &Engine, lang: Lang) -> Result<ScanView, ErrorView> {
    let items = engine
        .scan_and_save(&ScanRequest::default())
        .map_err(|e| map_engine_error(lang, &e))?;
    render_scan(engine, lang, &items)
}

/// The `scan` document for `items`. The engine says which items a selection
/// could not plan; the Scan page locks them.
pub(crate) fn render_scan(
    engine: &Engine,
    lang: Lang,
    items: &[kitx9_sweep_core::Item],
) -> Result<ScanView, ErrorView> {
    let excluded: Vec<Option<Excluded>> = engine
        .selection_exclusions(items)
        .map_err(|e| map_engine_error(lang, &e))?
        .iter()
        .map(|e| e.as_ref().map(Excluded::from))
        .collect();
    let actions: Vec<_> = items.iter().map(|i| engine.action_for(i)).collect();
    Ok(ScanView::render(items, &excluded, &actions, lang))
}

pub(crate) fn explain_inner(
    engine: &Engine,
    lang: Lang,
    target: &str,
) -> Result<ExplainView, ErrorView> {
    match engine.explain(target) {
        Ok(explanation) => Ok(explanation.view(lang)),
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
    let ids: Vec<ItemId> = item_ids.iter().map(|id| ItemId(id.clone())).collect();
    let outcome = engine
        .plan_selected(&ids)
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(PlanView::render(&outcome.plan, outcome.shortfall, lang))
}

pub(crate) fn list_plans_inner(engine: &Engine, lang: Lang) -> Result<Vec<PlanView>, ErrorView> {
    let summaries = engine
        .list_plans()
        .map_err(|e| map_engine_error(lang, &e))?;
    let mut views = Vec::with_capacity(summaries.len());
    for summary in summaries {
        if let Ok(plan) = engine.load_plan(&summary.plan_hash) {
            views.push(render_desktop_plan(engine, &plan, &summary.status, lang));
        }
    }
    Ok(views)
}

pub(crate) fn get_plan_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<PlanView, ErrorView> {
    let stored = engine
        .stored_plan(&PlanHash(hash.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(render_desktop_plan(
        engine,
        &stored.plan,
        &stored.status,
        lang,
    ))
}

pub(crate) fn approve_inner(
    engine: &Engine,
    lang: Lang,
    attempts: &ApprovalAttempts,
    hash: &str,
    code: &str,
) -> Result<Approval, ErrorView> {
    let approver = GuiApprover {
        code: code.to_owned(),
    };
    match engine.approve_with_attempts(attempts, hash, &approver) {
        Ok(approval) => Ok(approval),
        Err(EngineError::ApprovalLocked) => {
            let mut view = map_engine_error(lang, &EngineError::ApprovalLocked);
            view.message = text(lang, "approve.gui_locked");
            Err(view)
        }
        Err(err) => Err(map_engine_error(lang, &err)),
    }
}

/// The user's settings; the defaults when none are stored.
pub(crate) fn get_settings_inner(engine: &Engine, lang: Lang) -> Result<UserSettings, ErrorView> {
    engine.settings().map_err(|e| map_engine_error(lang, &e))
}

/// Validates and stores the user's settings, replacing the previous ones.
/// Exclusions only add to the protected list, so no code is asked for.
pub(crate) fn set_settings_inner(
    engine: &Engine,
    lang: Lang,
    settings: UserSettings,
) -> Result<UserSettings, ErrorView> {
    engine
        .set_settings(settings)
        .map_err(|e| map_engine_error(lang, &e))
}

pub(crate) fn get_policy_inner(engine: &Engine, lang: Lang) -> PolicyStateView {
    engine.policy_status().view(lang)
}

pub(crate) fn propose_policy_inner(
    engine: &Engine,
    lang: Lang,
    settings: PolicySettingsInput,
) -> Result<PolicyProposalView, ErrorView> {
    let proposal = engine
        .propose_policy(&settings.into(), HumanSurface::Gui)
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(PolicyProposalView {
        code: proposal.policy.confirmation_code(),
        policy: proposal.policy,
        current: proposal.current,
        widens: proposal.widens,
    })
}

/// Stores the settings. Turning on or widening needs `code`; narrowing and
/// turning off never look at it.
pub(crate) fn set_policy_inner(
    engine: &Engine,
    lang: Lang,
    attempts: &ApprovalAttempts,
    settings: PolicySettingsInput,
    code: &str,
) -> Result<PolicyStateView, ErrorView> {
    let approver = GuiPolicyApprover {
        code: code.to_owned(),
    };
    match engine.set_policy_with_attempts(attempts, &settings.into(), HumanSurface::Gui, &approver)
    {
        Ok(_) => Ok(engine.policy_status().view(lang)),
        Err(EngineError::ApprovalLocked) => {
            let mut view = map_engine_error(lang, &EngineError::ApprovalLocked);
            view.message = text(lang, "approve.gui_policy_locked");
            Err(view)
        }
        Err(err) => Err(map_engine_error(lang, &err)),
    }
}

/// Why the policy would not run this stored plan now, in `lang`; empty when it
/// would, or when auto-approve is off (then there is nothing to explain).
/// Read-only: it never applies anything.
pub(crate) fn policy_gaps_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<Vec<PolicyGapView>, ErrorView> {
    let stored = engine
        .stored_plan(&PlanHash(hash.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))?;
    if engine.policy_status().state == kitx9_sweep_core::PolicyState::Off {
        return Ok(Vec::new());
    }
    Ok(match engine.policy_coverage(&stored.plan) {
        Ok(_) => Vec::new(),
        Err(gaps) => gaps
            .into_iter()
            .map(|g| PolicyGapView::render(g, lang))
            .collect(),
    })
}

pub(crate) fn turn_off_policy_inner(
    engine: &Engine,
    lang: Lang,
) -> Result<PolicyStateView, ErrorView> {
    engine
        .turn_off_policy(HumanSurface::Gui)
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(engine.policy_status().view(lang))
}

pub(crate) fn apply_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<ApplyResult, ErrorView> {
    match engine.apply_or_pending(&PlanHash(hash.to_owned())) {
        Ok(ApplyOutcome::Applied(report)) => Ok(ApplyResult::Applied(report)),
        Ok(ApplyOutcome::PendingApproval(pending)) => {
            Ok(ApplyResult::Pending(pending.localized(lang)))
        }
        Err(e) => Err(map_engine_error(lang, &e)),
    }
}

pub(crate) fn runs_inner(engine: &Engine, lang: Lang) -> Result<RunsView, ErrorView> {
    let listing = engine
        .list_runs_report()
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(RunsView::new(listing.runs, listing.skipped))
}

pub(crate) fn doctor_inner(engine: &Engine, lang: Lang, source: LangSource) -> DoctorView {
    engine.doctor(lang, source)
}

pub(crate) fn overview_inner(engine: &Engine, lang: Lang) -> Result<OverviewView, ErrorView> {
    engine.overview().map_err(|e| map_engine_error(lang, &e))
}

pub(crate) fn run_detail_inner(
    engine: &Engine,
    lang: Lang,
    run_id: &str,
) -> Result<RunDetailView, ErrorView> {
    engine
        .show_run(&RunId(run_id.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))
}

pub(crate) fn undo_inner(
    engine: &Engine,
    lang: Lang,
    run_id: &str,
) -> Result<UndoReportView, ErrorView> {
    let report = engine
        .undo(&RunId(run_id.to_owned()))
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(report)
}

/// Purges with the retention from `config`. The window is not a terminal,
/// so a configured retention below the default is refused by the engine
/// (`purge_needs_tty`), as it is for any caller without one.
pub(crate) fn purge_inner(
    engine: &Engine,
    lang: Lang,
    config: &Config,
) -> Result<PurgeReportView, ErrorView> {
    let report = engine
        .purge(&PurgeRequest::from_config(config, false, false))
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(report)
}

#[tauri::command]
pub fn get_language(state: State<'_, AppState>) -> Lang {
    state.lang.get()
}

/// Switches the language for every later call and the tray, and remembers it
/// in the desktop's own settings file.
pub(crate) fn set_language_inner(
    shared: &SharedLang,
    state_dir: &std::path::Path,
    code: &str,
) -> Result<Lang, ErrorView> {
    let lang: Lang = code.parse().map_err(|_| {
        ErrorView::new(
            shared.get(),
            ErrorCode::Internal,
            &[("detail", &format!("unknown language: {code}"))],
        )
    })?;
    shared.set(lang);
    let settings = DesktopSettings {
        lang: Some(lang.code().to_owned()),
    };
    if let Err(err) = settings.save(state_dir) {
        tracing::warn!(error = %err, "could not remember the language choice");
    }
    Ok(lang)
}

#[tauri::command]
pub fn set_language(state: State<'_, AppState>, lang: String) -> Result<Lang, ErrorView> {
    let dir = state.engine.state_dir();
    let result = set_language_inner(&state.lang, &dir, &lang);
    if result.is_ok() {
        state.tray.refresh();
    }
    result
}

/// The user's home directory, for `~` path display. `None` when unknown.
fn home_dir_of(engine: &Engine) -> Option<String> {
    engine
        .vars()
        .get(Var::Home)
        .and_then(|p| p.to_str())
        .map(str::to_owned)
}

/// The OS and whether the window shows a system material behind the sidebar.
#[tauri::command]
pub fn window_look(look: State<'_, crate::chrome::WindowLook>) -> crate::chrome::WindowLook {
    *look
}

/// Whether the app can read the folders macOS protects. `not_applicable` on
/// other systems. Reads only.
#[tauri::command]
pub async fn full_disk_access(
    state: State<'_, AppState>,
) -> Result<crate::fda::FullDiskAccessState, ErrorView> {
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(crate::fda::check)
        .await
        .map_err(|e| spawn_err(lang, e))
}

/// Opens the Full Disk Access pane of System Settings (macOS only).
#[tauri::command]
pub fn open_full_disk_access_settings(state: State<'_, AppState>) -> Result<(), ErrorView> {
    crate::fda::open_settings().map_err(|detail| {
        ErrorView::new(
            state.lang.get(),
            ErrorCode::Internal,
            &[("detail", &detail)],
        )
    })
}

/// Whether a path this app reported (a scanned item, or an entry of `run_id`)
/// is still on disk. Anything else is refused.
#[tauri::command]
pub async fn path_exists(
    state: State<'_, AppState>,
    path: String,
    run_id: Option<String>,
) -> Result<bool, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || {
        crate::reveal::path_exists_inner(&engine, lang, &path, run_id.as_deref())
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

/// Shows a path this app reported in Finder, Explorer or the file manager.
#[tauri::command]
pub async fn reveal_path(
    state: State<'_, AppState>,
    path: String,
    run_id: Option<String>,
) -> Result<(), ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || {
        let target = crate::reveal::reveal_target(&engine, lang, &path, run_id.as_deref())?;
        crate::reveal::reveal(lang, &target)
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

/// The largest files and folders inside a "Check first" item of the latest
/// scan. Reads only, and gives up after a bounded walk.
#[tauri::command]
pub async fn largest_inside(
    state: State<'_, AppState>,
    path: String,
) -> Result<crate::inside::LargestInsideView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || {
        crate::inside::largest_inside_inner(&engine, lang, &path)
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub fn get_home_dir(state: State<'_, AppState>) -> Option<String> {
    home_dir_of(&state.engine)
}

#[tauri::command]
pub async fn scan(state: State<'_, AppState>) -> Result<ScanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || scan_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

/// `scan`, with one progress update per location on `on_progress`.
#[tauri::command]
pub async fn scan_stream(
    state: State<'_, AppState>,
    on_progress: Channel<ScanProgress>,
) -> Result<ScanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || {
        crate::consumer::scan_stream_inner(&engine, lang, &|progress| {
            // A closed window stops listening; the scan still finishes.
            let _ = on_progress.send(progress);
        })
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

/// Stops the running scan (Stop on the Scanning page). The stopped scan is
/// not saved: the previous scan stays the latest one.
#[tauri::command]
pub fn scan_cancel(state: State<'_, AppState>) {
    crate::consumer::scan_cancel_inner(&state.engine);
}

/// The saved latest scan as a `scan` document, `None` before the first scan
/// (See last results after a stopped scan).
#[tauri::command]
pub async fn last_scan(state: State<'_, AppState>) -> Result<Option<ScanView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || crate::consumer::last_scan_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn disk_space(state: State<'_, AppState>) -> Result<DiskSpaceView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || crate::consumer::disk_space_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

/// One-click clean of the ticked items, approved by the in-app confirmation
/// (ADR 0011). Only this window has it; agent surfaces never do.
#[tauri::command]
pub async fn clean_selected(
    state: State<'_, AppState>,
    item_ids: Vec<String>,
    confirmed_check_first: bool,
    on_progress: Channel<crate::consumer::CleanProgress>,
) -> Result<CleanResultView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        crate::consumer::clean_selected_stream_inner(
            &engine,
            lang,
            &item_ids,
            confirmed_check_first,
            &|progress| {
                // A closed window stops listening; the clean still finishes.
                let _ = on_progress.send(progress);
            },
        )
    })
    .await
    .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

#[tauri::command]
pub async fn explain(state: State<'_, AppState>, target: String) -> Result<ExplainView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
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
    let lang = state.lang.get();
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
pub async fn list_plans(state: State<'_, AppState>) -> Result<Vec<PlanView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || list_plans_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn get_plan(state: State<'_, AppState>, hash: String) -> Result<PlanView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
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
    let lang = state.lang.get();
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
    approval_status_of(&state.attempts, &hash)
}

#[tauri::command]
pub async fn apply(state: State<'_, AppState>, hash: String) -> Result<ApplyResult, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || apply_inner(&engine, lang, &hash))
        .await
        .map_err(|e| spawn_err(lang, e))?;
    if result.is_ok() {
        tray.refresh();
    }
    result
}

/// The project folders the scan uses while none are saved; Settings show
/// them as "auto-detected".
#[tauri::command]
pub fn detected_project_folders(state: State<'_, AppState>) -> Vec<String> {
    let Some(home) = state.engine.vars().get(Var::Home) else {
        return Vec::new();
    };
    crate::project_roots::detect(home, state.engine.os(), crate::project_roots::is_real_dir)
        .iter()
        .filter_map(|path| path.to_str().map(str::to_owned))
        .collect()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<UserSettings, ErrorView> {
    get_settings_inner(&state.engine, state.lang.get())
}

#[tauri::command]
pub fn set_settings(
    state: State<'_, AppState>,
    settings: UserSettings,
) -> Result<UserSettings, ErrorView> {
    set_settings_inner(&state.engine, state.lang.get(), settings)
}

#[tauri::command]
pub fn get_policy(state: State<'_, AppState>) -> PolicyStateView {
    get_policy_inner(&state.engine, state.lang.get())
}

#[tauri::command]
pub fn propose_policy(
    state: State<'_, AppState>,
    settings: PolicySettingsInput,
) -> Result<PolicyProposalView, ErrorView> {
    propose_policy_inner(&state.engine, state.lang.get(), settings)
}

#[tauri::command]
pub async fn set_policy(
    state: State<'_, AppState>,
    settings: PolicySettingsInput,
    code: String,
) -> Result<PolicyStateView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    let attempts = state.attempts.clone();
    tauri::async_runtime::spawn_blocking(move || {
        set_policy_inner(&engine, lang, &attempts, settings, &code)
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn policy_gaps(
    state: State<'_, AppState>,
    hash: String,
) -> Result<Vec<PolicyGapView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || policy_gaps_inner(&engine, lang, &hash))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn turn_off_policy(state: State<'_, AppState>) -> Result<PolicyStateView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || turn_off_policy_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn runs(state: State<'_, AppState>) -> Result<RunsView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || runs_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn doctor(state: State<'_, AppState>) -> Result<DoctorView, ErrorView> {
    let engine = state.engine.clone();
    let (lang, source) = (state.lang.get(), state.lang_source);
    tauri::async_runtime::spawn_blocking(move || doctor_inner(&engine, lang, source))
        .await
        .map_err(|e| spawn_err(lang, e))
}

#[tauri::command]
pub async fn overview(state: State<'_, AppState>) -> Result<OverviewView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || overview_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn run_detail(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<RunDetailView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
    tauri::async_runtime::spawn_blocking(move || run_detail_inner(&engine, lang, &run_id))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn undo(state: State<'_, AppState>, run_id: String) -> Result<UndoReportView, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang.get();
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
    let lang = state.lang.get();
    let tray = state.tray.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        // Read on every purge, so an edit to config.toml applies without a
        // restart, as it does for the CLI.
        purge_inner(&engine, lang, &kitx9_sweep_platform::load_config())
    })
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
    use kitx9_sweep_core::RunStatus;
    use kitx9_sweep_core::output::PlanStatusCode;
    use kitx9_sweep_engine::ports::StateStore;
    use kitx9_sweep_engine::usecases::attempts::MAX_WRONG_CODES;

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
risk = "user_data"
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

    fn applied(result: ApplyResult) -> ApplyReport {
        match result {
            ApplyResult::Applied(report) => report,
            ApplyResult::Pending(p) => panic!("still waiting for approval: {p:?}"),
        }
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
            stale_err.message.contains("stale-item-id"),
            "{}",
            stale_err.message
        );
        assert!(
            stale_err.message.contains(&kitx9_sweep_core::i18n::format(
                Lang::Vi,
                "plan.selection_unknown",
                &[("ids", "stale-item-id")]
            )),
            "{}",
            stale_err.message
        );

        let plan = create_plan_inner(&engine, Lang::En, &ids).expect("create plan");
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.confirmation_code.len(), 4);

        let fetched = get_plan_inner(&engine, Lang::En, plan.plan_hash.as_str()).expect("get plan");
        assert_eq!(fetched.plan_hash, plan.plan_hash);
        assert_eq!(fetched.status, Some(PlanStatusCode::Pending));
        assert_eq!(fetched.home_dir.as_deref(), Some("/home/u"));

        let listed = list_plans_inner(&engine, Lang::En).expect("list plans");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].plan_hash, plan.plan_hash);
        assert_eq!(listed[0].status, Some(PlanStatusCode::Pending));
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
            Some(PlanStatusCode::Pending)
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
            Some(PlanStatusCode::Approved)
        );
        apply_inner(&engine, Lang::En, p1.plan_hash.as_str()).unwrap();
        assert_eq!(
            get_plan_inner(&engine, Lang::En, p1.plan_hash.as_str())
                .unwrap()
                .status,
            Some(PlanStatusCode::Applied)
        );

        // Create a second plan and let it expire.
        world.clock.advance_hours(1);
        let p2 = create_plan_inner(&engine, Lang::En, &[dl_id]).unwrap();
        world.clock.advance_hours(25);

        let listed = list_plans_inner(&engine, Lang::En).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].plan_hash, p2.plan_hash);
        assert_eq!(listed[0].status, Some(PlanStatusCode::Expired));
        assert_eq!(listed[1].plan_hash, p1.plan_hash);
        assert_eq!(listed[1].status, Some(PlanStatusCode::Applied));
    }

    #[test]
    fn doctor_and_overview_read_the_engine_and_change_nothing() {
        let (_world, engine) = test_world();
        let doctor = doctor_inner(&engine, Lang::En, LangSource::Default);
        assert_eq!(doctor.schema, "kitx9-sweep/doctor@2");
        assert!(!doctor.checks.is_empty());

        assert!(
            overview_inner(&engine, Lang::En)
                .unwrap()
                .latest_scan
                .is_none()
        );
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let overview = overview_inner(&engine, Lang::En).unwrap();
        assert_eq!(overview.schema, "kitx9-sweep/overview@1");
        let scan = overview.latest_scan.unwrap();
        assert_eq!(scan.totals.items, scanned.items.len() as u64);
        assert_eq!(scan.totals.bytes, scanned.totals.bytes);
        assert_eq!(overview.plans_waiting_for_approval, 0);
    }

    fn on_settings() -> PolicySettingsInput {
        PolicySettingsInput {
            enabled: true,
            allow_user_data: false,
            allow_native_commands: false,
            max_bytes: None,
            expires_at: None,
        }
    }

    #[test]
    fn settings_default_round_trip_and_exclusions_reach_the_scan() {
        let (_world, engine) = test_world();
        assert_eq!(
            get_settings_inner(&engine, Lang::En).unwrap(),
            UserSettings::default()
        );
        let before = scan_inner(&engine, Lang::En).unwrap();
        assert!(before.items.iter().any(|i| i.path.ends_with("go-build")));

        let s = UserSettings {
            project_roots: vec!["/home/u/code".into()],
            exclusions: vec!["/home/u/.cache/go-build".into()],
            ..UserSettings::default()
        };
        assert_eq!(set_settings_inner(&engine, Lang::En, s.clone()).unwrap(), s);
        assert_eq!(get_settings_inner(&engine, Lang::En).unwrap(), s);
        let after = scan_inner(&engine, Lang::En).unwrap();
        assert!(!after.items.iter().any(|i| i.path.ends_with("go-build")));

        let bad = UserSettings {
            exclusions: vec!["relative".into()],
            ..UserSettings::default()
        };
        let err = set_settings_inner(&engine, Lang::En, bad).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidArguments);
        assert_eq!(get_settings_inner(&engine, Lang::En).unwrap(), s);
    }

    #[test]
    fn policy_is_off_until_a_human_turns_it_on() {
        let (_world, engine) = test_world();
        let view = get_policy_inner(&engine, Lang::En);
        assert_eq!(view.state, kitx9_sweep_core::PolicyState::Off);
        assert!(view.policy.is_none());
    }

    #[test]
    fn turning_on_needs_the_code_of_the_proposal_and_off_does_not() {
        let (_world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let proposal = propose_policy_inner(&engine, Lang::En, on_settings()).unwrap();
        assert!(proposal.widens);
        assert_eq!(proposal.code.len(), 4);

        let empty = set_policy_inner(&engine, Lang::En, &attempts, on_settings(), "").unwrap_err();
        assert_eq!(empty.code, ErrorCode::ApprovalDenied);
        let wrong =
            set_policy_inner(&engine, Lang::En, &attempts, on_settings(), "ZZZZ").unwrap_err();
        assert_eq!(wrong.code, ErrorCode::ApprovalDenied);
        assert_eq!(
            get_policy_inner(&engine, Lang::En).state,
            kitx9_sweep_core::PolicyState::Off
        );
        assert_eq!(attempts.status("policy").attempts_left, MAX_WRONG_CODES - 2);

        // The code shown before is still right when the save is stamped later.
        let view = set_policy_inner(
            &engine,
            Lang::En,
            &attempts,
            on_settings(),
            &proposal.code.to_lowercase(),
        )
        .expect("turn on with the code");
        assert_eq!(view.state, kitx9_sweep_core::PolicyState::On);
        assert_eq!(
            view.policy.as_ref().map(|p| p.approved_by),
            Some(HumanSurface::Gui)
        );
        assert_eq!(attempts.status("policy").attempts_left, MAX_WRONG_CODES);

        let off = turn_off_policy_inner(&engine, Lang::En).expect("off needs no code");
        assert_eq!(off.state, kitx9_sweep_core::PolicyState::Off);
    }

    #[test]
    fn a_code_for_other_settings_does_not_turn_it_on() {
        let (_world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let narrow = propose_policy_inner(&engine, Lang::En, on_settings()).unwrap();
        let wide = PolicySettingsInput {
            allow_user_data: true,
            ..on_settings()
        };
        let err = set_policy_inner(&engine, Lang::En, &attempts, wide, &narrow.code).unwrap_err();
        assert_eq!(err.code, ErrorCode::ApprovalDenied);
        assert_eq!(
            get_policy_inner(&engine, Lang::En).state,
            kitx9_sweep_core::PolicyState::Off
        );
    }

    #[test]
    fn three_wrong_policy_codes_lock_widening_but_not_narrowing() {
        let (_world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let code = propose_policy_inner(&engine, Lang::En, on_settings())
            .unwrap()
            .code;
        set_policy_inner(&engine, Lang::En, &attempts, on_settings(), &code).unwrap();
        let wide = PolicySettingsInput {
            allow_user_data: true,
            ..on_settings()
        };
        for _ in 0..MAX_WRONG_CODES {
            set_policy_inner(&engine, Lang::En, &attempts, wide, "ZZZZ").unwrap_err();
        }
        let right = propose_policy_inner(&engine, Lang::En, wide).unwrap().code;
        let locked = set_policy_inner(&engine, Lang::En, &attempts, wide, &right).unwrap_err();
        assert_eq!(locked.message, text(Lang::En, "approve.gui_policy_locked"));
        assert!(attempts.status("policy").locked);
        // Narrowing (here: a size limit) is never locked.
        let narrow = PolicySettingsInput {
            max_bytes: Some(1024),
            ..on_settings()
        };
        let view = set_policy_inner(&engine, Lang::En, &attempts, narrow, "").unwrap();
        assert_eq!(view.state, kitx9_sweep_core::PolicyState::On);
        assert!(turn_off_policy_inner(&engine, Lang::En).is_ok());
    }

    #[test]
    fn policy_gaps_explain_why_a_plan_still_waits() {
        let (world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids: Vec<String> = scanned.items.iter().map(|i| i.id.0.clone()).collect();
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        let hash = plan.plan_hash.as_str();

        // Off: nothing to explain.
        assert!(
            policy_gaps_inner(&engine, Lang::En, hash)
                .unwrap()
                .is_empty()
        );

        let code = propose_policy_inner(&engine, Lang::En, on_settings())
            .unwrap()
            .code;
        set_policy_inner(&engine, Lang::En, &attempts, on_settings(), &code).unwrap();
        let gaps = policy_gaps_inner(&engine, Lang::Vi, hash).unwrap();
        let codes: Vec<_> = gaps.iter().map(|g| g.code).collect();
        assert_eq!(codes, vec![kitx9_sweep_core::PolicyGap::UserDataItem]);
        assert_eq!(gaps[0].message, text(Lang::Vi, "policy.gap.user_data_item"));
        // Reading the gaps applied nothing.
        assert!(
            world
                .state
                .load_approval(&plan.plan_hash)
                .ok()
                .flatten()
                .is_none()
        );
    }

    #[test]
    fn an_expiry_in_the_past_is_refused() {
        let (_world, engine) = test_world();
        let past = PolicySettingsInput {
            expires_at: Some(1),
            ..on_settings()
        };
        let err = propose_policy_inner(&engine, Lang::En, past).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidPolicy);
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

        let report =
            applied(apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).expect("apply"));
        assert!(!report.run_id.0.is_empty());

        let all_runs = runs_inner(&engine, Lang::En).expect("runs").runs;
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
        let (world, engine) = test_world();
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
            world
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
        let (world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let attempts = ApprovalAttempts::default();
        let hash = plan.plan_hash.as_str();
        for _ in 0..MAX_WRONG_CODES {
            assert!(!attempts.status(hash).locked);
            approve_inner(&engine, Lang::En, &attempts, hash, "ZZZZ").unwrap_err();
        }
        assert!(attempts.status(hash).locked);
        let err =
            approve_inner(&engine, Lang::En, &attempts, hash, &plan.confirmation_code).unwrap_err();
        assert_eq!(err.message, text(Lang::En, "approve.gui_locked"));
        assert!(
            world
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
        let (world, engine) = test_world();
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
        assert!(reached_engine <= usize::from(MAX_WRONG_CODES));
        assert!(attempts.status(&hash).locked);
        assert!(
            world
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
        assert_eq!(attempts.status(&unknown).attempts_left, MAX_WRONG_CODES);
    }

    #[test]
    fn correct_code_records_gui_approval() {
        let (world, engine) = test_world();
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
        let stored = world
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
        let report = applied(apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).unwrap());

        let runs = runs_inner(&engine, Lang::En).expect("runs").runs;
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

        let runs_after = runs_inner(&engine, Lang::En).expect("runs after undo").runs;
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
        let young = purge_inner(&engine, Lang::En, &Config::default()).expect("purge young");
        assert_eq!(young.purged_items, 0);
        assert_eq!(young.freed_bytes, 0);
        assert_eq!(young.skipped_young, 1);
        assert_eq!(world.trash.tickets().len(), 1);
        assert!(world.trash.purged().is_empty());

        // Still skipped just before the 72h mark.
        world.clock.advance_hours(71);
        let still_young = purge_inner(&engine, Lang::En, &Config::default()).expect("purge at 71h");
        assert_eq!(still_young.purged_items, 0);
        assert_eq!(still_young.freed_bytes, 0);
        assert_eq!(still_young.skipped_young, 1);
        assert_eq!(world.trash.tickets().len(), 1);

        // Advancing past 72h retention makes it eligible.
        world.clock.advance_hours(2);
        let aged = purge_inner(&engine, Lang::En, &Config::default()).expect("purge aged");
        assert_eq!(aged.purged_items, 1);
        assert_eq!(aged.freed_bytes, 4096);
        assert_eq!(aged.skipped_young, 0);
        assert!(world.trash.tickets().is_empty());
    }

    #[test]
    fn purge_follows_the_configured_retention_and_never_purges_early() {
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
        world.clock.advance_hours(100);

        // A short retention from config.toml is an immediate purge, which the
        // window (not a terminal) may not do.
        let short = Config {
            purge_retention_hours: 0,
            ..Config::default()
        };
        let err = purge_inner(&engine, Lang::En, &short).unwrap_err();
        assert_eq!(err.code, ErrorCode::PurgeNeedsTty);
        assert!(err.message.contains("72 hours"), "{}", err.message);
        assert!(world.trash.purged().is_empty());

        // A longer one is honored.
        let long = Config {
            purge_retention_hours: 168,
            ..Config::default()
        };
        let report = purge_inner(&engine, Lang::En, &long).unwrap();
        assert_eq!((report.purged_items, report.skipped_young), (0, 1));
        world.clock.advance_hours(68);
        assert_eq!(
            purge_inner(&engine, Lang::En, &long).unwrap().purged_items,
            1
        );
    }

    #[test]
    fn an_applied_plan_cannot_be_approved_or_applied_again() {
        let (world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        let attempts = ApprovalAttempts::default();
        let hash = plan.plan_hash.as_str();
        approve_inner(&engine, Lang::En, &attempts, hash, &plan.confirmation_code).unwrap();
        let report = applied(apply_inner(&engine, Lang::En, hash).unwrap());
        undo_inner(&engine, Lang::En, report.run_id.0.as_str()).unwrap();
        let tickets = world.trash.tickets().len();

        let err = apply_inner(&engine, Lang::En, hash).unwrap_err();
        assert_eq!(err.code, ErrorCode::PlanAlreadyApplied);
        assert!(
            err.message.contains(report.run_id.0.as_str()),
            "{}",
            err.message
        );
        let err =
            approve_inner(&engine, Lang::En, &attempts, hash, &plan.confirmation_code).unwrap_err();
        assert_eq!(err.code, ErrorCode::PlanAlreadyApplied);
        assert_eq!(world.trash.tickets().len(), tickets);
    }

    #[test]
    fn apply_while_unapproved_returns_the_pending_document_not_an_error() {
        let (_world, engine) = test_world();
        let plan = fresh_plan(&engine);
        let result = apply_inner(&engine, Lang::En, plan.plan_hash.as_str()).unwrap();
        let ApplyResult::Pending(pending) = &result else {
            panic!("expected pending, got {result:?}");
        };
        assert_eq!(pending.plan_hash, plan.plan_hash);
        assert_eq!(pending.confirmation_code, plan.confirmation_code);
        let json = serde_json::to_value(&result).unwrap();
        assert_eq!(json["schema"], "kitx9-sweep/pending@1");
        assert_eq!(json["code"], "pending_approval");
        assert_eq!(
            json_keys(&json),
            BTreeSet::from([
                "schema".into(),
                "code".into(),
                "plan_hash".into(),
                "confirmation_code".into(),
                "how".into(),
                "policy_gaps".into(),
            ])
        );
        assert_eq!(json["policy_gaps"][0]["code"], "policy_off");
    }

    #[test]
    fn scan_locks_items_the_engine_would_not_plan_and_create_plan_names_them() {
        let (world, engine) = test_world();
        world.process.hold("/home/u/.cache/go-build/a.obj", 7, "go");
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let go = scanned
            .items
            .iter()
            .find(|i| i.rule.as_str() == "go.build-cache")
            .unwrap();
        assert!(!go.plannable);
        assert_eq!(go.exclusion.as_ref().unwrap().code, "held");
        let dl = scanned
            .items
            .iter()
            .find(|i| i.rule.as_str() == "downloads.old")
            .unwrap();
        assert!(dl.plannable && dl.exclusion.is_none());

        let err =
            create_plan_inner(&engine, Lang::En, &[go.id.0.clone(), dl.id.0.clone()]).unwrap_err();
        assert_eq!(err.code, ErrorCode::EmptySelection);
        assert!(err.message.contains(&go.id.0), "{}", err.message);
        assert!(!err.message.contains(&dl.id.0), "{}", err.message);
        assert!(list_plans_inner(&engine, Lang::En).unwrap().is_empty());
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
            BTreeSet::from([
                "schema".into(),
                "items".into(),
                "totals".into(),
                "groups".into()
            ])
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
                "title".into(),
                "consequence".into(),
                "reason".into(),
                "cost".into(),
                "rule".into(),
                "held_by".into(),
                "contains_protected".into(),
                "selected".into(),
                "plannable".into(),
                "needs_terminal".into(),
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
                "title".into(),
                "consequence".into(),
                "reason".into(),
                "cost".into(),
                "rule".into(),
                "held_by".into(),
                "contains_protected".into(),
                "selected".into(),
                "plannable".into(),
                "needs_terminal".into(),
                "action".into(),
                "undoable".into(),
            ])
        );
        let listed_plans = list_plans_inner(&engine, Lang::En).unwrap();
        let listed_plan_json = serde_json::to_value(&listed_plans[0]).unwrap();
        assert_eq!(json_keys(&listed_plan_json), json_keys(&desktop_plan_json));

        let attempts = ApprovalAttempts::default();
        let status_json =
            serde_json::to_value(approval_status_of(&attempts, plan_view.plan_hash.as_str()))
                .unwrap();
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

        let apply_report =
            applied(apply_inner(&engine, Lang::En, plan_view.plan_hash.as_str()).unwrap());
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

        let run_list = runs_inner(&engine, Lang::En).unwrap().runs;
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

        let purge_view = purge_inner(&engine, Lang::En, &Config::default()).unwrap();
        let purge_json = serde_json::to_value(&purge_view).unwrap();
        assert_eq!(
            json_keys(&purge_json),
            BTreeSet::from([
                "schema".into(),
                "purged_items".into(),
                "freed_bytes".into(),
                "skipped_young".into(),
                "skipped_identity".into(),
                "skipped_runs".into(),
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

    #[test]
    fn set_language_switches_later_calls_and_is_remembered() {
        let dir = std::env::temp_dir().join(format!("kitx9-setlang-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let shared = SharedLang::new(Lang::En);

        let lang = set_language_inner(&shared, &dir, "vi").expect("vi is known");
        assert_eq!((lang, shared.get()), (Lang::Vi, Lang::Vi));
        assert_eq!(DesktopSettings::load(&dir).lang.as_deref(), Some("vi"));

        assert_eq!(text(shared.get(), "tray.open"), text(Lang::Vi, "tray.open"));
        assert_ne!(text(shared.get(), "tray.open"), text(Lang::En, "tray.open"));

        let err = set_language_inner(&shared, &dir, "xx").expect_err("unknown code");
        assert_eq!(err.code, ErrorCode::Internal);
        assert_eq!(shared.get(), Lang::Vi, "a rejected code changes nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
