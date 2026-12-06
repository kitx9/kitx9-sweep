//! `apply --plan <hash|file>` and `agent apply`.

use std::path::Path;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    ApplyReport, ExitCode, Lang, PendingApproval, Plan, PlanHash, RunOutcome, RunStatus,
};
use kitx9_sweep_engine::{Engine, EngineError};

use crate::cli::ApplyArgs;
use crate::output;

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
        Err(EngineError::ApprovalRequired(hash)) => {
            // The one body for exit 75: what an agent tells the human.
            output::print_json(&PendingApproval::new(hash));
            ExitCode::ApprovalPending
        }
        Err(e) => {
            let detail = e.to_string();
            output::error(lang, e.code(), &[("command", "apply"), ("detail", &detail)])
        }
    }
}

/// `target` is a plan file, or a plan hash of a stored plan.
fn execute(engine: &Engine, target: &Path) -> Result<ApplyReport, EngineError> {
    if target.is_file() {
        let text = std::fs::read_to_string(target)
            .map_err(|e| EngineError::InvalidPlan(format!("{}: {e}", target.display())))?;
        let plan: Plan =
            serde_json::from_str(&text).map_err(|e| EngineError::InvalidPlan(e.to_string()))?;
        return engine.apply_plan(&plan);
    }
    let hash = target.to_string_lossy();
    if hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return engine.apply(&PlanHash(hash.to_ascii_lowercase()));
    }
    Err(EngineError::InvalidPlan(format!(
        "{}: not a plan file or plan hash",
        target.display()
    )))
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
        &[("size", &output::human_size(report.freed_now))],
    ));
    line(format(
        lang,
        "apply.pending_trash",
        &[("size", &output::human_size(report.pending_trash))],
    ));
    if !report.skipped.is_empty() {
        line(format(
            lang,
            "apply.skipped",
            &[("count", &report.skipped.len().to_string())],
        ));
        for e in &report.skipped {
            let reason = match &e.outcome {
                RunOutcome::Skipped { reason } => text(
                    lang,
                    match reason {
                        SkipReason::Missing => "apply.reason.missing",
                        SkipReason::Changed => "apply.reason.changed",
                        SkipReason::Held => "apply.reason.held",
                        SkipReason::Protected => "apply.reason.protected",
                        SkipReason::Link => "apply.reason.link",
                    },
                ),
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
    use kitx9_sweep_core::{Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, PlanAction};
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
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 4096,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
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
}
