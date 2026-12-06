//! Thin Tauri command adapters over `kitx9_sweep_engine` use cases.
//!
//! No business logic lives here: each command delegates to the engine and maps
//! results to JSON output types from `kitx9_sweep_core`.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::output::{ErrorView, ExplainView, ItemView, PlanView, ReasonView, ScanView};
use kitx9_sweep_core::{
    ApplyReport, Approval, ApprovedBy, ErrorCode, Lang, Plan, PlanHash, Risk, Run, Timestamp,
    schema_tag,
};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortResult};
use kitx9_sweep_engine::usecases::plan::{Explanation, PlanRequest};
use kitx9_sweep_engine::usecases::scan::ScanRequest;
use kitx9_sweep_engine::{Engine, EngineError, PortError};
use serde::Serialize;
use tauri::State;

/// Shared desktop application state managed by Tauri.
#[derive(Debug, Clone)]
pub struct AppState {
    pub engine: Engine,
    pub lang: Lang,
    pub attempts: ApprovalAttempts,
}

impl AppState {
    pub fn new(engine: Engine, lang: Lang) -> Self {
        Self {
            engine,
            lang,
            attempts: ApprovalAttempts::default(),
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
            ErrorCode::InvalidArguments,
            &[("detail", "item_ids must not be empty")],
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
                &[("detail", "no stored scan available")],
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
            ErrorCode::InvalidPlan,
            &[(
                "detail",
                "none of the selected items matched the latest scan",
            )],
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
            ErrorCode::InvalidPlan,
            &[("detail", &text(lang, "plan.empty"))],
        ));
    }
    Ok(PlanView::render(&outcome.plan, outcome.shortfall, lang))
}

pub(crate) fn list_plans_inner(engine: &Engine, lang: Lang) -> Result<Vec<PlanView>, ErrorView> {
    let hashes = engine
        .ports()
        .state
        .list_plans()
        .map_err(|e| map_engine_error(lang, &EngineError::Port(e)))?;
    let mut plans = Vec::with_capacity(hashes.len());
    for hash in hashes {
        if let Ok(plan) = engine.ports().state.load_plan(&hash) {
            plans.push(plan);
        }
    }
    plans.sort_by(|a, b| {
        b.created_at
            .cmp(&a.created_at)
            .then_with(|| a.plan_hash.as_str().cmp(b.plan_hash.as_str()))
    });
    Ok(plans
        .iter()
        .map(|p| PlanView::render(p, None, lang))
        .collect())
}

pub(crate) fn get_plan_inner(
    engine: &Engine,
    lang: Lang,
    hash: &str,
) -> Result<PlanView, ErrorView> {
    let plan_hash = PlanHash(hash.to_owned());
    let plan = engine
        .ports()
        .state
        .load_plan(&plan_hash)
        .map_err(|e| map_engine_error(lang, &EngineError::Port(e)))?;
    if !plan.verify_hash() || plan.plan_hash != plan_hash {
        return Err(map_engine_error(lang, &EngineError::PlanHashMismatch));
    }
    Ok(PlanView::render(&plan, None, lang))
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

pub(crate) fn runs_inner(engine: &Engine, lang: Lang) -> Result<Vec<Run>, ErrorView> {
    let ids = engine
        .ports()
        .state
        .list_runs()
        .map_err(|e| map_engine_error(lang, &EngineError::Port(e)))?;
    let mut runs = Vec::with_capacity(ids.len());
    for id in ids {
        let run = engine
            .ports()
            .state
            .load_run(&id)
            .map_err(|e| map_engine_error(lang, &EngineError::Port(e)))?;
        runs.push(run);
    }
    runs.sort_by(|a, b| {
        b.started_at
            .cmp(&a.started_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Ok(runs)
}

pub(crate) fn undo_inner(lang: Lang, _run_id: &str) -> Result<(), ErrorView> {
    Err(ErrorView::new(
        lang,
        ErrorCode::NotImplemented,
        &[("command", "undo")],
    ))
}

pub(crate) fn purge_inner(lang: Lang) -> Result<(), ErrorView> {
    Err(ErrorView::new(
        lang,
        ErrorCode::NotImplemented,
        &[("command", "purge")],
    ))
}

#[tauri::command]
pub fn get_language(state: State<'_, AppState>) -> Lang {
    state.lang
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
    tauri::async_runtime::spawn_blocking(move || create_plan_inner(&engine, lang, &item_ids))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn list_plans(state: State<'_, AppState>) -> Result<Vec<PlanView>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || list_plans_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn get_plan(state: State<'_, AppState>, hash: String) -> Result<PlanView, ErrorView> {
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
    tauri::async_runtime::spawn_blocking(move || {
        approve_inner(&engine, lang, &attempts, &hash, &code)
    })
    .await
    .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub fn approval_status(state: State<'_, AppState>, hash: String) -> ApprovalStatus {
    state.attempts.status(&hash)
}

#[tauri::command]
pub async fn apply(state: State<'_, AppState>, hash: String) -> Result<ApplyReport, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || apply_inner(&engine, lang, &hash))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn runs(state: State<'_, AppState>) -> Result<Vec<Run>, ErrorView> {
    let engine = state.engine.clone();
    let lang = state.lang;
    tauri::async_runtime::spawn_blocking(move || runs_inner(&engine, lang))
        .await
        .map_err(|e| spawn_err(lang, e))?
}

#[tauri::command]
pub async fn undo(state: State<'_, AppState>, run_id: String) -> Result<(), ErrorView> {
    undo_inner(state.lang, &run_id)
}

#[tauri::command]
pub async fn purge(state: State<'_, AppState>) -> Result<(), ErrorView> {
    purge_inner(state.lang)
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
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids: Vec<String> = scanned.items.iter().map(|i| i.id.0.clone()).collect();

        let empty_err = create_plan_inner(&engine, Lang::En, &[]).unwrap_err();
        assert_eq!(empty_err.code, ErrorCode::InvalidArguments);

        let plan = create_plan_inner(&engine, Lang::En, &ids).expect("create plan");
        assert_eq!(plan.items.len(), 2);
        assert_eq!(plan.confirmation_code.len(), 4);

        let fetched = get_plan_inner(&engine, Lang::En, plan.plan_hash.as_str()).expect("get plan");
        assert_eq!(fetched.plan_hash, plan.plan_hash);

        let listed = list_plans_inner(&engine, Lang::En).expect("list plans");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].plan_hash, plan.plan_hash);
    }

    #[test]
    fn approve_requires_confirmation_code_and_records_gui() {
        let (_world, engine) = test_world();
        let scanned = scan_inner(&engine, Lang::En).unwrap();
        let ids = vec![scanned.items[0].id.0.clone()];
        let plan = create_plan_inner(&engine, Lang::En, &ids).unwrap();
        let attempts = ApprovalAttempts::default();

        let empty_code = approve_inner(&engine, Lang::En, &attempts, plan.plan_hash.as_str(), "").unwrap_err();
        assert_eq!(empty_code.code, ErrorCode::ApprovalDenied);

        let wrong_code =
            approve_inner(&engine, Lang::En, &attempts, plan.plan_hash.as_str(), "ZZZZ").unwrap_err();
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
        let err = approve_inner(&engine, Lang::En, &attempts, plan.plan_hash.as_str(), "ZZZZ")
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
        let err = approve_inner(&engine, Lang::En, &attempts, hash, &plan.confirmation_code)
            .unwrap_err();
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
                    let h = if i % 2 == 0 { hash.to_uppercase() } else { hash.clone() };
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
        assert!(engine.ports().state.load_approval(&plan.plan_hash).ok().flatten().is_none());
    }

    #[test]
    fn expired_or_unknown_plan_does_not_burn_attempts() {
        let (_world, engine) = test_world();
        let attempts = ApprovalAttempts::default();
        let unknown = "0".repeat(64);
        approve_inner(&engine, Lang::En, &attempts, &unknown, "ZZZZ").unwrap_err();
        assert_eq!(attempts.status(&unknown).attempts_left, MAX_APPROVAL_ATTEMPTS);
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
    fn unimplemented_commands_return_typed_error() {
        let undo_err = undo_inner(Lang::En, "run-1").unwrap_err();
        assert_eq!(undo_err.code, ErrorCode::NotImplemented);
        let purge_err = purge_inner(Lang::En).unwrap_err();
        assert_eq!(purge_err.code, ErrorCode::NotImplemented);
    }

    #[test]
    fn ipc_json_shapes() {
        let (_world, engine) = test_world();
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

        let approval = approve_inner(
            &engine,
            Lang::En,
            &ApprovalAttempts::default(),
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
                "schema".into(),
                "id".into(),
                "plan_hash".into(),
                "started_at".into(),
                "finished_at".into(),
                "status".into(),
                "entries".into(),
            ])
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
