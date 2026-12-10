//! `apply --plan <hash|file>` and `agent apply`.

use std::path::Path;

use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{ApplyReport, ExitCode, Lang, RunOutcome, RunStatus};
use kitx9_sweep_engine::{Engine, EngineError, PortError};

use crate::cli::ApplyArgs;
use crate::output;
use crate::plan_file::{Target, load_plan_target};

/// Runs the command and returns the process exit code: 0 on success, 3 when
/// items were skipped, 75 while the plan is not approved.
pub fn run(engine: &Engine, args: &ApplyArgs, lang: Lang, json: bool) -> ExitCode {
    match execute(engine, &args.plan) {
        Ok(report) => {
            if json {
                output::print_json(&report);
            } else {
                print!("{}", render(&report, lang));
            }
            exit_code(&report)
        }
        // The one body for exit 75 (`pending@1`, with why the auto-approve
        // policy did not cover the plan): what an agent tells the human.
        Err(e) => output::engine_error(lang, &e),
    }
}

/// `target` is a plan file, or a plan hash of a stored plan.
fn execute(engine: &Engine, target: &Path) -> Result<ApplyReport, EngineError> {
    let loaded = match load_plan_target(target) {
        // `apply` has always reported an unusable target as an invalid plan.
        Err(EngineError::Port(PortError::NotFound(_))) => {
            return Err(EngineError::InvalidPlan(format!(
                "{}: not a plan file or plan hash",
                target.display()
            )));
        }
        other => other?,
    };
    match loaded {
        Target::Plan(plan) => engine.apply_plan(&plan),
        Target::Hash(hash) => engine.apply(&hash),
    }
}

fn exit_code(report: &ApplyReport) -> ExitCode {
    match report.status {
        RunStatus::Completed => ExitCode::Success,
        RunStatus::Partial => ExitCode::Partial,
        RunStatus::Failed | RunStatus::Undone => ExitCode::Error,
    }
}

fn render(report: &ApplyReport, lang: Lang) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    line(format(lang, "apply.run_id", &[("id", &report.run_id.0)]));
    line(format(
        lang,
        "apply.freed_now",
        &[("size", &display::size(report.freed_now))],
    ));
    line(format(
        lang,
        "apply.pending_trash",
        &[("size", &display::size(report.pending_trash))],
    ));
    if !report.skipped.is_empty() {
        line(format(
            lang,
            "apply.skipped",
            &[("count", &report.skipped.len().to_string())],
        ));
        for e in &report.skipped {
            let reason = match &e.outcome {
                RunOutcome::Skipped { reason } => text(lang, reason.message_key()),
                RunOutcome::Failed { code } => {
                    format(lang, "apply.reason.failed", &[("code", code)])
                }
                _ => String::new(),
            };
            line(format(
                lang,
                "apply.skipped_item",
                &[("path", &e.path), ("reason", &reason)],
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_core::{
        Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Plan, PlanAction, PlanHash,
    };
    use kitx9_sweep_core::{PlanItem, Risk, RuleId, Timestamp};
    use kitx9_sweep_engine::ports::{Clock, FileSystem, StateStore};
    use kitx9_sweep_engine::testing::FakeWorld;

    fn world_with_plan(changed: bool) -> (FakeWorld, Plan) {
        let w = FakeWorld::new();
        let path = "/home/u/.cache/go-build";
        w.fs.add_file(format!("{path}/f"), 10);
        let identity = w.fs.symlink_metadata(Path::new(path)).unwrap().identity;
        let item = Item {
            id: ItemId::from_path(path),
            path: path.into(),
            category: Category::AppCache,
            risk: Risk::Regenerable,
            rule: RuleId::new("app-cache.user-apps").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 4096,
                estimate: false,
            },
            reason_key: "rule.app-cache.user-apps.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: Some(identity),
            selected: true,
        };
        let plan = Plan::new(
            Os::Linux,
            w.clock.now(),
            vec![PlanItem {
                item,
                action: PlanAction::Trash,
            }],
        );
        if changed {
            w.fs.set_mtime(path, Timestamp(1));
        }
        w.state.save_plan(&plan).unwrap();
        (w, plan)
    }

    fn approve(w: &FakeWorld, plan: &Plan) {
        let now = w.clock.now();
        w.state
            .save_approval(&Approval::new(
                plan.plan_hash.clone(),
                ApprovedBy::Tty,
                now,
                now.plus_hours(1),
            ))
            .unwrap();
    }

    fn args(hash: &PlanHash) -> ApplyArgs {
        ApplyArgs {
            plan: hash.0.clone().into(),
        }
    }

    #[test]
    fn unapproved_exits_75() {
        let (w, plan) = world_with_plan(false);
        let code = run(&w.engine, &args(&plan.plan_hash), Lang::En, true);
        assert_eq!(code.code(), 75);
        assert!(w.trash.tickets().is_empty());
    }

    #[test]
    fn approved_and_clean_exits_0() {
        let (w, plan) = world_with_plan(false);
        approve(&w, &plan);
        let code = run(&w.engine, &args(&plan.plan_hash), Lang::En, true);
        assert_eq!(code.code(), 0);
        assert_eq!(w.trash.tickets().len(), 1);
    }

    #[test]
    fn partial_exits_3() {
        let (w, plan) = world_with_plan(true);
        approve(&w, &plan);
        let code = run(&w.engine, &args(&plan.plan_hash), Lang::En, false);
        assert_eq!(code.code(), 3);
        assert!(w.trash.tickets().is_empty());
    }

    #[test]
    fn rejects_a_target_that_is_neither_file_nor_hash() {
        let (w, _) = world_with_plan(false);
        let a = ApplyArgs {
            plan: "nope".into(),
        };
        assert_eq!(run(&w.engine, &a, Lang::En, true).code(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_plan_file_that_is_a_link() {
        let (w, plan) = world_with_plan(false);
        approve(&w, &plan);
        let dir = std::env::temp_dir().join(format!("kitx9-apply-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let real = dir.join("plan.json");
        std::fs::write(&real, serde_json::to_vec(&plan).unwrap()).unwrap();
        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let via_link = ApplyArgs { plan: link };
        assert_eq!(run(&w.engine, &via_link, Lang::En, true).code(), 1);
        assert!(w.trash.tickets().is_empty(), "nothing was applied");
        // The same plan through its real path is applied.
        let direct = ApplyArgs { plan: real };
        assert_eq!(run(&w.engine, &direct, Lang::En, true).code(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
