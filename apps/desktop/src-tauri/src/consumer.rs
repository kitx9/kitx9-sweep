//! The consumer flow (Smart Scan, Scanning, Results, Cleaned): scan progress,
//! disk space and the one-click clean.
//!
//! The one-click clean is the only place that approves a plan without the
//! typed code (ADR 0011). It exists only in this GUI process, as a Tauri
//! command; the CLI agent commands and the MCP server have no such path, so a
//! plan an agent makes still needs the code. The plan is built here from the
//! items the user ticked, holds only moves to the trash (native cleanup
//! commands cannot be undone and are left out), and is recorded as approved
//! `by: gui` with method `gui_confirm`.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use kitx9_sweep_core::i18n::{self, format, text};
use kitx9_sweep_core::output::{
    CleanResultView, CleanSkippedView, DiskSpaceView, ErrorView, ScanPlaceView, ScanProgress,
    ScanView,
};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    Approval, ApprovalMethod, ApprovedBy, Category, ErrorCode, Item, ItemId, Lang, Plan,
    PlanAction, Risk, RuleId, RunEntry, RunOutcome, Timestamp,
};
use kitx9_sweep_engine::error::SelectionError;
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortResult};
use kitx9_sweep_engine::usecases::scan::{CancelToken, ScanRequest, ScanScope, ScanStep};
use kitx9_sweep_engine::{Engine, EngineError};
use kitx9_sweep_rules::{Scope, Var};
use serde::Serialize;

use crate::commands::{map_engine_error, render_scan};
use crate::project_roots;

/// The plain-language title of an item; the rule id when the rule has none.
pub(crate) fn item_title(lang: Lang, item: &Item) -> String {
    i18n::lookup(lang, &item.rule.title_key()).unwrap_or_else(|| item.rule.to_string())
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// What the consumer scan looks at: the global caches and the build folders
/// of projects under the user's project folders (Settings), or under the
/// common ones that exist when none are saved.
pub(crate) fn scan_request(engine: &Engine, lang: Lang) -> Result<ScanRequest, ErrorView> {
    let settings = engine.settings().map_err(|e| map_engine_error(lang, &e))?;
    Ok(ScanRequest {
        scope: ScanScope::All,
        roots: project_roots::effective(
            &settings.project_roots,
            engine.vars().get(Var::Home).map(|h| h.as_path()),
            engine.os(),
            project_roots::is_real_dir,
        ),
    })
}

/// The place a location belongs to, as the Scanning screen names it: its
/// rule's title, or for a project build folder the projects group and the
/// project folder it is under.
fn scan_place(
    engine: &Engine,
    lang: Lang,
    roots: &[PathBuf],
    rule: &RuleId,
    path: &Path,
) -> ScanPlaceView {
    let found = engine.rules().get(rule);
    let category = found.map_or(Category::Other, |r| r.category);
    if !found.is_some_and(|r| r.scope == Scope::Projects) {
        return ScanPlaceView {
            label: i18n::lookup(lang, &rule.title_key()).unwrap_or_else(|| rule.to_string()),
            root: None,
            category,
        };
    }
    ScanPlaceView {
        label: text(lang, "scan.progress.projects"),
        root: roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .map(|root| root.display().to_string()),
        category,
    }
}

/// Scans and stores the scan like `scan`, sending `on_progress` one update
/// per location checked and a last one when the results are ready.
///
/// A scan stopped by [`scan_cancel_inner`], or replaced by a newer scan,
/// fails with the `cancelled` error and is not stored.
pub(crate) fn scan_stream_inner(
    engine: &Engine,
    lang: Lang,
    on_progress: &(dyn Fn(ScanProgress) + Sync),
) -> Result<ScanView, ErrorView> {
    let total = AtomicU32::new(0);
    let request = scan_request(engine, lang)?;
    let on_step = |step: &ScanStep<'_>| {
        total.store(to_u32(step.total), Ordering::Relaxed);
        let current = scan_place(engine, lang, &request.roots, step.rule, step.path);
        let mut places: Vec<ScanPlaceView> = Vec::new();
        if step.done == 1 {
            for (rule, path) in step.planned {
                let place = scan_place(engine, lang, &request.roots, rule, path);
                if !places.contains(&place) {
                    places.push(place);
                }
            }
        }
        on_progress(ScanProgress {
            done: to_u32(step.done),
            total: to_u32(step.total),
            current_label: current.label,
            current_root: current.root,
            places,
            found_bytes: step.found_bytes,
        });
    };
    let items = engine
        .scan_and_save_with_progress(&request, &CancelToken::new(), &on_step)
        .map_err(|e| map_engine_error(lang, &e))?;
    let view = render_scan(engine, lang, &items)?;
    let total = total.load(Ordering::Relaxed);
    on_progress(ScanProgress {
        done: total,
        total,
        current_label: text(lang, "scan.progress.finishing"),
        current_root: None,
        places: Vec::new(),
        found_bytes: view.totals.bytes.bytes_reclaimable,
    });
    Ok(view)
}

/// Stops the running scan; nothing happens when no scan runs.
pub(crate) fn scan_cancel_inner(engine: &Engine) {
    engine.cancel_scan();
}

/// The saved latest scan rendered like `scan`; `None` when there is none.
pub(crate) fn last_scan_inner(engine: &Engine, lang: Lang) -> Result<Option<ScanView>, ErrorView> {
    let Some(record) = engine
        .latest_scan()
        .map_err(|e| map_engine_error(lang, &e))?
    else {
        return Ok(None);
    };
    render_scan(engine, lang, &record.items).map(Some)
}

/// Size, free space and mount point of the volume holding the home folder.
pub(crate) fn disk_space_inner(engine: &Engine, lang: Lang) -> Result<DiskSpaceView, ErrorView> {
    let space = engine
        .home_disk_space()
        .map_err(|e| map_engine_error(lang, &e))?;
    Ok(DiskSpaceView {
        total_bytes: space.total_bytes,
        free_bytes: space.free_bytes,
        mount: space.mount.display().to_string(),
    })
}

/// The in-app confirmation: the user pressed Clean on a plan built in this
/// window. Approves only plans that move items to the trash, and items of
/// risk `user_data` only after the user confirmed they checked them.
struct GuiConfirmApprover {
    confirmed_check_first: bool,
}

impl Approver for GuiConfirmApprover {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        let refused = plan.items.iter().any(|pi| {
            !matches!(pi.action, PlanAction::Trash)
                || (pi.item.risk == Risk::UserData && !self.confirmed_check_first)
        });
        if refused {
            return Ok(ApprovalDecision::Denied);
        }
        Ok(ApprovalDecision::Approved(
            Approval::new(
                plan.plan_hash.clone(),
                ApprovedBy::Gui,
                now,
                plan.expires_at,
            )
            .with_method(ApprovalMethod::GuiConfirm),
        ))
    }
}

fn skip_reason(lang: Lang, entry: &RunEntry) -> String {
    match &entry.outcome {
        // The engine's wording speaks of a plan, which this screen never shows.
        RunOutcome::Skipped {
            reason: SkipReason::Changed,
        } => text(lang, "clean.skipped_changed"),
        RunOutcome::Skipped { reason } => text(lang, reason.message_key()),
        RunOutcome::Failed { code } => format(lang, "clean.skipped_failed", &[("code", code)]),
        // Not reported as skipped by `apply`.
        RunOutcome::Trashed { .. } | RunOutcome::NativeCommandRan { .. } => String::new(),
    }
}

fn titles(lang: Lang, items: &[&Item]) -> String {
    items
        .iter()
        .map(|i| item_title(lang, i))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A refused selection in the window's words: the engine's message speaks of
/// plans and item ids. The code stays the engine's.
fn selection_error(lang: Lang, scanned: &[Item], err: &EngineError) -> ErrorView {
    let mut view = map_engine_error(lang, err);
    let EngineError::Selection(why) = err else {
        return view;
    };
    view.message = match why {
        SelectionError::Rejected { unknown, refused } if unknown.is_empty() => {
            let items: Vec<&Item> = refused
                .iter()
                .filter_map(|(id, _)| scanned.iter().find(|i| &i.id == id))
                .collect();
            format(lang, "clean.refused", &[("items", &titles(lang, &items))])
        }
        _ => text(lang, "clean.stale"),
    };
    view
}

/// One item of a running clean, for the window's progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CleanProgress {
    pub done: u64,
    pub total: u64,
    pub item_id: String,
    /// It went to the Trash; `false` when it was skipped or failed.
    pub moved: bool,
}

/// [`clean_selected_stream_inner`] for tests that do not watch the progress.
#[cfg(test)]
pub(crate) fn clean_selected_inner(
    engine: &Engine,
    lang: Lang,
    item_ids: &[String],
    confirmed_check_first: bool,
) -> Result<CleanResultView, ErrorView> {
    clean_selected_stream_inner(engine, lang, item_ids, confirmed_check_first, &|_| {})
}

/// Builds a plan from the ticked items, approves it by the in-app
/// confirmation and applies it, reporting each item as it is dealt with.
///
/// * Items of risk `user_data` ("Check first") need `confirmed_check_first`;
///   without it nothing is planned and the error names them.
/// * Items whose rule cleans with a native command (not undoable) are left
///   out of the plan and reported in `skipped`.
/// * Everything else goes through the same checks as any plan: selection
///   rules, re-verification at apply time, audit first, trash only.
pub(crate) fn clean_selected_stream_inner(
    engine: &Engine,
    lang: Lang,
    item_ids: &[String],
    confirmed_check_first: bool,
    on_progress: &dyn Fn(CleanProgress),
) -> Result<CleanResultView, ErrorView> {
    let scanned: Vec<Item> = engine
        .latest_scan()
        .map_err(|e| map_engine_error(lang, &e))?
        .map(|record| record.items)
        .unwrap_or_default();
    let mut selected: Vec<&Item> = Vec::new();
    for id in item_ids {
        if let Some(item) = scanned.iter().find(|i| &i.id.0 == id)
            && !selected.iter().any(|s| s.id == item.id)
        {
            selected.push(item);
        }
    }

    let unchecked: Vec<&Item> = selected
        .iter()
        .copied()
        .filter(|i| i.risk == Risk::UserData)
        .collect();
    if !unchecked.is_empty() && !confirmed_check_first {
        let mut view = ErrorView::new(lang, ErrorCode::ApprovalDenied, &[]);
        view.message = format(
            lang,
            "clean.check_first",
            &[("items", &titles(lang, &unchecked))],
        );
        return Err(view);
    }

    let native: Vec<&Item> = selected
        .iter()
        .copied()
        .filter(|i| !matches!(engine.action_for(i), PlanAction::Trash))
        .collect();
    let mut skipped: Vec<CleanSkippedView> = native
        .iter()
        .map(|i| CleanSkippedView {
            id: i.id.0.clone(),
            title: item_title(lang, i),
            reason: text(lang, "clean.skipped_native"),
        })
        .collect();
    // Ids not in the scan stay in, so the engine names them in its error.
    let to_trash: Vec<ItemId> = item_ids
        .iter()
        .filter(|id| !native.iter().any(|n| &n.id.0 == *id))
        .map(|id| ItemId(id.clone()))
        .collect();
    if to_trash.is_empty() && !native.is_empty() {
        let mut view = ErrorView::new(lang, ErrorCode::EmptySelection, &[]);
        view.message = format(
            lang,
            "clean.nothing_to_trash",
            &[("items", &titles(lang, &native))],
        );
        return Err(view);
    }

    let free_before = engine.home_disk_space().map(|d| d.free_bytes).ok();
    let plan = engine
        .plan_selected(&to_trash)
        .map_err(|e| selection_error(lang, &scanned, &e))?
        .plan;
    engine
        .approve_plan(
            &plan,
            &GuiConfirmApprover {
                confirmed_check_first,
            },
        )
        .map_err(|e| map_engine_error(lang, &e))?;
    let total = plan.items.len() as u64;
    let done = Cell::new(0);
    let report = engine
        .apply_plan_observed(&plan, &|entry| {
            done.set(done.get() + 1);
            on_progress(CleanProgress {
                done: done.get(),
                total,
                item_id: entry.item_id.0.clone(),
                moved: matches!(entry.outcome, RunOutcome::Trashed { .. }),
            });
        })
        .map_err(|e| map_engine_error(lang, &e))?;
    let free_after = engine.home_disk_space().map(|d| d.free_bytes).ok();

    skipped.extend(report.skipped.iter().map(|entry| {
        let title = plan
            .items
            .iter()
            .find(|pi| pi.item.id == entry.item_id)
            .map(|pi| item_title(lang, &pi.item))
            .unwrap_or_else(|| entry.path.clone());
        CleanSkippedView {
            id: entry.item_id.0.clone(),
            title,
            reason: skip_reason(lang, entry),
        }
    }));
    Ok(CleanResultView {
        run_id: report.run_id,
        moved_bytes: report.pending_trash,
        item_count: (plan.items.len() - report.skipped.len()) as u64,
        skipped,
        // A reading that failed repeats the other one, never a made-up gain.
        free_before: free_before.or(free_after).unwrap_or(0),
        free_after: free_after.or(free_before).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::Mutex;

    use kitx9_sweep_core::audit::AuditEvent;
    use kitx9_sweep_core::{Os, PlanHash, UserSettings};
    use kitx9_sweep_engine::ports::StateStore;
    use kitx9_sweep_engine::testing::FakeWorld;
    use kitx9_sweep_engine::usecases::approve::GUI_CONFIRM_TTL_MS;
    use kitx9_sweep_engine::usecases::scan::ScanScope;
    use kitx9_sweep_rules::{PathVars, RuleSet, Var};

    use super::*;
    use crate::commands::{
        ApplyResult, apply_inner, approve_inner, create_plan_inner, runs_inner, scan_inner,
    };
    use kitx9_sweep_engine::usecases::attempts::ApprovalAttempts;

    fn rules() -> RuleSet {
        let src = r#"
[[rule]]
id = "go.build-cache"
category = "go"
risk = "regenerable"
scope = "global"
reason_key = "rule.go.build-cache.reason"
paths.linux = ["{cache}/go-build"]

[[rule]]
id = "go.mod-cache"
category = "go"
risk = "redownload"
scope = "global"
reason_key = "rule.go.mod-cache.reason"
paths.linux = ["{home}/go/pkg/mod"]

[rule.native]
program = "go"
args = ["clean", "-modcache"]

[[rule]]
id = "xcode.archives"
category = "xcode"
risk = "user_data"
scope = "global"
reason_key = "rule.xcode.archives.reason"
paths.linux = ["{home}/Archives"]
"#;
        RuleSet::from_sources([("test.toml", src)]).expect("valid test rules")
    }

    fn world() -> FakeWorld {
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp");
        let w = FakeWorld::with(vars, rules());
        w.fs.add_file("/home/u/.cache/go-build/a.obj", 4096);
        w.fs.add_file("/home/u/go/pkg/mod/m.zip", 8192);
        w.fs.add_file("/home/u/Archives/app.xcarchive", 16384);
        w
    }

    /// Scans and returns the item id of each rule, by rule id.
    fn scan_ids(engine: &Engine) -> std::collections::HashMap<String, String> {
        scan_inner(engine, Lang::En)
            .unwrap()
            .items
            .into_iter()
            .map(|i| (i.rule.to_string(), i.id.0))
            .collect()
    }

    fn trashed_paths(w: &FakeWorld) -> BTreeSet<String> {
        w.trash
            .tickets()
            .iter()
            .map(|t| t.original_path.clone())
            .collect()
    }

    #[test]
    fn user_data_needs_check_first_or_nothing_happens() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let pick = vec![ids["go.build-cache"].clone(), ids["xcode.archives"].clone()];

        let err = clean_selected_inner(&w.engine, Lang::En, &pick, false).unwrap_err();
        assert_eq!(err.code, ErrorCode::ApprovalDenied);
        let en_title = text(Lang::En, "rule.xcode.archives.title");
        assert!(err.message.contains(&en_title), "{}", err.message);
        let vi = clean_selected_inner(&w.engine, Lang::Vi, &pick, false).unwrap_err();
        let vi_title = text(Lang::Vi, "rule.xcode.archives.title");
        assert!(vi.message.contains(&vi_title), "{}", vi.message);
        assert_ne!(en_title, vi_title);
        // Refused before planning: no plan, approval, run or trash move.
        assert!(w.engine.list_plans().unwrap().is_empty());
        assert!(w.trash.tickets().is_empty());
        assert!(runs_inner(&w.engine, Lang::En).unwrap().runs.is_empty());

        let done = clean_selected_inner(&w.engine, Lang::En, &pick, true).unwrap();
        assert_eq!(done.item_count, 2);
        assert_eq!(done.moved_bytes, 4096 + 16384);
        assert!(done.skipped.is_empty());
        assert_eq!(
            trashed_paths(&w),
            BTreeSet::from([
                "/home/u/.cache/go-build".to_owned(),
                "/home/u/Archives".to_owned()
            ])
        );
    }

    #[test]
    fn the_approver_refuses_unconfirmed_user_data_and_native_commands() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let all: Vec<ItemId> = ids.values().map(|id| ItemId(id.clone())).collect();
        let plan = w.engine.plan_selected(&all).unwrap().plan;
        let now = w.engine.now();
        for confirmed in [false, true] {
            let approver = GuiConfirmApprover {
                confirmed_check_first: confirmed,
            };
            assert_eq!(
                approver.request(&plan, now).unwrap(),
                ApprovalDecision::Denied
            );
        }
    }

    #[test]
    fn scan_items_of_native_command_rules_need_terminal() {
        let w = world();
        let view = scan_inner(&w.engine, Lang::En).unwrap();
        let flagged: BTreeSet<&str> = view
            .items
            .iter()
            .filter(|i| i.needs_terminal)
            .map(|i| i.rule.as_str())
            .collect();
        assert_eq!(flagged, BTreeSet::from(["go.mod-cache"]));
        let path = view.items.iter().find(|i| i.needs_terminal).unwrap();
        let explained = w.engine.explain(&path.path).unwrap().view(Lang::En);
        assert!(explained.item.unwrap().needs_terminal);
    }

    #[test]
    fn native_commands_are_left_out_and_reported_as_skipped() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let pick = vec![ids["go.build-cache"].clone(), ids["go.mod-cache"].clone()];

        let done = clean_selected_inner(&w.engine, Lang::En, &pick, false).unwrap();
        assert_eq!(done.item_count, 1);
        assert_eq!(done.moved_bytes, 4096);
        assert_eq!(done.skipped.len(), 1);
        let skipped = &done.skipped[0];
        assert_eq!(skipped.id, ids["go.mod-cache"]);
        assert_eq!(skipped.title, text(Lang::En, "rule.go.mod-cache.title"));
        assert_eq!(skipped.reason, text(Lang::En, "clean.skipped_native"));
        // No native command ran and the plan holds only the trash move.
        assert!(w.tools.calls().is_empty(), "{:?}", w.tools.calls());
        let run = w.state.load_run(&done.run_id).unwrap();
        let plan = w.engine.load_plan(&run.plan_hash).unwrap();
        assert_eq!(plan.items.len(), 1);
        assert!(matches!(plan.items[0].action, PlanAction::Trash));
        assert!(w.fs.exists("/home/u/go/pkg/mod/m.zip"));

        // Only native items: nothing to move, nothing planned.
        let w = world();
        let ids = scan_ids(&w.engine);
        let err = clean_selected_inner(&w.engine, Lang::En, &[ids["go.mod-cache"].clone()], true)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::EmptySelection);
        assert!(
            err.message
                .contains(&text(Lang::En, "rule.go.mod-cache.title"))
        );
        assert!(w.engine.list_plans().unwrap().is_empty());
        assert!(w.tools.calls().is_empty());
    }

    #[test]
    fn the_run_and_audit_log_record_the_in_app_confirmation() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let done =
            clean_selected_inner(&w.engine, Lang::En, &[ids["go.build-cache"].clone()], false)
                .unwrap();

        let run = w.state.load_run(&done.run_id).unwrap();
        assert_eq!(run.approved_by, Some(ApprovedBy::Gui));
        assert_eq!(run.approval_method, Some(ApprovalMethod::GuiConfirm));
        assert!(!run.auto);
        let approval = w.state.load_approval(&run.plan_hash).unwrap().unwrap();
        assert_eq!(approval.by, ApprovedBy::Gui);
        assert_eq!(approval.method, Some(ApprovalMethod::GuiConfirm));
        // The confirmation is for this clean only, not a day-long approval.
        assert_eq!(approval.expires_at, approval.at.plus_ms(GUI_CONFIRM_TTL_MS));
        assert!(w.audit.records().iter().any(|r| r.event
            == AuditEvent::PlanApproved {
                plan_hash: run.plan_hash.clone(),
                by: ApprovedBy::Gui,
                policy_hash: None,
                method: Some(ApprovalMethod::GuiConfirm),
            }));
        let listed = runs_inner(&w.engine, Lang::En).unwrap().runs;
        assert_eq!(listed[0].approval_method, Some(ApprovalMethod::GuiConfirm));
        let json = serde_json::to_value(&listed[0]).unwrap();
        assert_eq!(json["approved_by"], "gui");
        assert_eq!(json["approval_method"], "gui_confirm");
    }

    #[test]
    fn other_plans_still_need_the_typed_code() {
        let w = world();
        let ids = scan_ids(&w.engine);
        // A plan made the agent way (or on the Plan page) waits for the code.
        let plan =
            create_plan_inner(&w.engine, Lang::En, &[ids["go.build-cache"].clone()]).unwrap();
        clean_selected_inner(&w.engine, Lang::En, &[ids["xcode.archives"].clone()], true).unwrap();
        let hash = plan.plan_hash.as_str();
        assert!(matches!(
            apply_inner(&w.engine, Lang::En, hash).unwrap(),
            ApplyResult::Pending(_)
        ));
        assert!(
            w.state
                .load_approval(&PlanHash(hash.to_owned()))
                .unwrap()
                .is_none()
        );
        // The typed code still works and records no method.
        approve_inner(
            &w.engine,
            Lang::En,
            &ApprovalAttempts::default(),
            hash,
            &plan.confirmation_code,
        )
        .unwrap();
        let ApplyResult::Applied(report) = apply_inner(&w.engine, Lang::En, hash).unwrap() else {
            panic!("approved plan applies");
        };
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.approval_method, None);
    }

    #[test]
    fn a_stale_selection_is_refused_by_the_engine() {
        let w = world();
        let no_scan = clean_selected_inner(&w.engine, Lang::En, &["x".into()], false).unwrap_err();
        assert_eq!(no_scan.code, ErrorCode::NotFound);
        scan_ids(&w.engine);
        let stale = clean_selected_inner(&w.engine, Lang::En, &["x".into()], false).unwrap_err();
        assert_eq!(stale.code, ErrorCode::EmptySelection);
        let empty = clean_selected_inner(&w.engine, Lang::En, &[], false).unwrap_err();
        assert_eq!(empty.code, ErrorCode::EmptySelection);
        assert!(w.trash.tickets().is_empty());
    }

    #[test]
    fn a_refused_clean_is_worded_without_plans_or_ids() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let id = ids["go.build-cache"].clone();
        // Excluded after the scan, so the selection is now refused.
        w.engine
            .set_settings(UserSettings {
                exclusions: vec!["/home/u/.cache/go-build".into()],
                ..UserSettings::default()
            })
            .unwrap();
        let err = clean_selected_inner(&w.engine, Lang::En, std::slice::from_ref(&id), false)
            .unwrap_err();
        assert_eq!(err.code, ErrorCode::EmptySelection);
        assert!(
            err.message
                .contains(&text(Lang::En, "rule.go.build-cache.title")),
            "{}",
            err.message
        );
        assert!(!err.message.contains(&id), "{}", err.message);
        assert!(!err.message.contains("plan"), "{}", err.message);
        assert!(w.trash.tickets().is_empty());

        let stale = clean_selected_inner(&w.engine, Lang::En, &["x".into()], false).unwrap_err();
        assert_eq!(stale.message, text(Lang::En, "clean.stale"));
    }

    #[test]
    fn clean_reports_each_item_as_it_moves() {
        let w = world();
        let ids = scan_ids(&w.engine);
        let id = ids["go.build-cache"].clone();
        let seen = Mutex::new(Vec::new());
        clean_selected_stream_inner(
            &w.engine,
            Lang::En,
            std::slice::from_ref(&id),
            false,
            &|p| {
                seen.lock().unwrap().push(p);
            },
        )
        .unwrap();
        assert_eq!(
            *seen.lock().unwrap(),
            [CleanProgress {
                done: 1,
                total: 1,
                item_id: id,
                moved: true,
            }]
        );
    }

    #[test]
    fn clean_reports_free_space_before_and_after() {
        let w = world();
        w.fs.set_free_bytes(1_000);
        let ids = scan_ids(&w.engine);
        let done =
            clean_selected_inner(&w.engine, Lang::En, &[ids["go.build-cache"].clone()], false)
                .unwrap();
        assert_eq!((done.free_before, done.free_after), (1_000, 1_000));
        let json = serde_json::to_value(&done).unwrap();
        let keys: BTreeSet<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(|k| k.as_str())
            .collect();
        assert_eq!(
            keys,
            BTreeSet::from([
                "run_id",
                "moved_bytes",
                "item_count",
                "skipped",
                "free_before",
                "free_after"
            ])
        );
    }

    #[test]
    fn scan_stream_reports_each_location_in_plain_language() {
        let w = world();
        let updates: Mutex<Vec<ScanProgress>> = Mutex::new(Vec::new());
        let view =
            scan_stream_inner(&w.engine, Lang::Vi, &|p| updates.lock().unwrap().push(p)).unwrap();
        let updates = updates.into_inner().unwrap();
        let total = updates[0].total;
        assert_eq!(total, 3, "one location per rule here");
        assert_eq!(
            updates.len(),
            total as usize + 1,
            "each location, then done"
        );
        for (n, u) in updates.iter().take(total as usize).enumerate() {
            assert_eq!(u.done, n as u32 + 1);
            assert!(!u.current_label.contains('.'), "{}", u.current_label);
        }
        assert!(
            updates
                .iter()
                .any(|u| u.current_label == text(Lang::Vi, "rule.go.build-cache.title"))
        );
        let last = updates.last().unwrap();
        assert_eq!((last.done, last.total), (total, total));
        assert_eq!(
            last.current_label,
            text(Lang::Vi, "scan.progress.finishing")
        );
        assert_eq!(last.found_bytes, view.totals.bytes.bytes_reclaimable);
        // Stored like `scan`, so a selection can be planned from it.
        assert_eq!(view, scan_inner(&w.engine, Lang::Vi).unwrap());
        let go = view
            .items
            .iter()
            .find(|i| i.rule.as_str() == "go.build-cache")
            .unwrap();
        assert_eq!(go.title, Some(text(Lang::Vi, "rule.go.build-cache.title")));
        assert_ne!(go.title, Some(text(Lang::En, "rule.go.build-cache.title")));
        assert_eq!(
            go.consequence,
            Some(text(Lang::Vi, "rule.go.build-cache.consequence"))
        );
        assert_eq!(view.groups.len(), 2);
        assert_eq!(view.groups[0].title, text(Lang::Vi, "category.go"));
    }

    fn project_world() -> FakeWorld {
        let src = r#"
[[rule]]
id = "projects.rust-target"
category = "project_build"
risk = "regenerable"
scope = "projects"
reason_key = "rule.projects.rust-target.reason"
cost_key = "rule.projects.rust-target.cost"
min_age_days = 14
dir_names = ["target"]
markers = ["Cargo.toml"]
"#;
        let rules = RuleSet::from_sources([("test.toml", src)]).expect("valid test rules");
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp");
        let w = FakeWorld::with(vars, rules);
        let now = w.engine.now().unix_ms();
        for (name, days) in [("old-app", 60), ("fresh-app", 3)] {
            let root = format!("/home/u/code/{name}");
            w.fs.add_file(format!("{root}/Cargo.toml"), 10);
            w.fs.add_file(format!("{root}/target/debug/bin"), 4096);
            for path in [
                format!("{root}/target"),
                format!("{root}/target/debug"),
                format!("{root}/target/debug/bin"),
            ] {
                w.fs.set_mtime(path, Timestamp::from_unix_ms(now - days * 86_400_000));
            }
        }
        w
    }

    #[test]
    fn the_scan_covers_projects_under_the_saved_folders() {
        let w = project_world();
        w.engine
            .set_settings(UserSettings {
                project_roots: vec!["/home/u/code".into()],
                ..UserSettings::default()
            })
            .unwrap();
        let request = scan_request(&w.engine, Lang::En).unwrap();
        assert_eq!(request.scope, ScanScope::All);
        assert_eq!(request.roots, [std::path::PathBuf::from("/home/u/code")]);

        let view = scan_stream_inner(&w.engine, Lang::En, &|_| {}).unwrap();
        let mut found: Vec<(&str, bool, Option<i64>)> = view
            .items
            .iter()
            .map(|i| (i.path.as_str(), i.selected, i.last_used_ms))
            .collect();
        found.sort();
        let now = w.engine.now().unix_ms();
        assert_eq!(
            found,
            [
                (
                    "/home/u/code/fresh-app/target",
                    false,
                    Some(now - 3 * 86_400_000)
                ),
                (
                    "/home/u/code/old-app/target",
                    true,
                    Some(now - 60 * 86_400_000)
                ),
            ]
        );
        // The recent project is listed with the minimum-age reason.
        let fresh = view
            .items
            .iter()
            .find(|i| i.path.contains("fresh"))
            .unwrap();
        assert_eq!(
            fresh.cost,
            Some(text(Lang::En, "scan.not_selected.min_age"))
        );
        assert_eq!(
            view.groups[0].title,
            text(Lang::En, "category.project_build")
        );
    }

    #[test]
    fn progress_lists_the_places_up_front_and_names_the_project_folder() {
        let w = project_world();
        w.engine
            .set_settings(UserSettings {
                project_roots: vec!["/home/u/code".into()],
                ..UserSettings::default()
            })
            .unwrap();
        let updates: Mutex<Vec<ScanProgress>> = Mutex::new(Vec::new());
        scan_stream_inner(&w.engine, Lang::En, &|p| updates.lock().unwrap().push(p)).unwrap();
        let updates = updates.into_inner().unwrap();
        let place = ScanPlaceView {
            label: text(Lang::En, "scan.progress.projects"),
            root: Some("/home/u/code".into()),
            category: Category::ProjectBuild,
        };
        // Two build folders under one project folder are one place.
        assert_eq!(updates[0].places, std::slice::from_ref(&place));
        assert_eq!(updates[0].current_label, place.label);
        assert_eq!(updates[0].current_root, place.root);
        assert!(updates[1..].iter().all(|u| u.places.is_empty()));
    }

    #[test]
    fn without_saved_folders_nothing_outside_the_detected_ones_is_scanned() {
        // The fake home does not exist on the real disk, so nothing is
        // detected and no project folder is walked.
        let w = project_world();
        let request = scan_request(&w.engine, Lang::En).unwrap();
        assert!(request.roots.is_empty());
        let view = scan_stream_inner(&w.engine, Lang::En, &|_| {}).unwrap();
        assert!(view.items.is_empty());
    }

    #[test]
    fn scan_cancel_stops_the_stream_and_keeps_the_previous_scan() {
        let w = world();
        let before = scan_inner(&w.engine, Lang::En).unwrap();
        let other = w.engine.clone();
        let updates = AtomicU32::new(0);
        let err = scan_stream_inner(&w.engine, Lang::Vi, &|_| {
            updates.fetch_add(1, Ordering::Relaxed);
            scan_cancel_inner(&other);
        })
        .unwrap_err();
        assert_eq!(err.code, ErrorCode::Cancelled);
        assert_eq!(err.message, text(Lang::Vi, "error.cancelled"));
        assert!(updates.load(Ordering::Relaxed) <= 3, "no last update");
        // The previous scan is still the one a selection is planned from.
        assert_eq!(
            w.engine.latest_scan().unwrap().unwrap().items.len(),
            before.items.len()
        );
        // See last results shows the scan saved before the stopped one.
        assert_eq!(
            last_scan_inner(&w.engine, Lang::En).unwrap(),
            Some(before.clone())
        );
        // With nothing running, Stop does nothing and the next scan saves.
        scan_cancel_inner(&w.engine);
        assert_eq!(scan_inner(&w.engine, Lang::En).unwrap(), before);
    }

    #[test]
    fn last_scan_is_none_before_the_first_scan() {
        let w = world();
        assert_eq!(last_scan_inner(&w.engine, Lang::En).unwrap(), None);
    }

    #[test]
    fn disk_space_reads_the_home_volume() {
        let w = world();
        w.fs.set_free_bytes(7);
        w.fs.set_total_bytes(70);
        let view = disk_space_inner(&w.engine, Lang::En).unwrap();
        assert_eq!(
            view,
            DiskSpaceView {
                total_bytes: 70,
                free_bytes: 7,
                mount: "/".into()
            }
        );
    }
}
