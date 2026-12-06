//! `agent status`: read-only state of one plan, or of the recent plans and
//! runs. Always JSON. It never approves, applies or writes.
//!
//! Exit codes: 0 approved, applied, undone or partly applied (and the
//! overview); 75 waiting for approval; 1 the plan does not exist or has
//! expired, with the error `code` saying which.

use std::fs;
use std::path::Path;

use kitx9_sweep_core::output::{
    PlanState, PlanStatusView, RecentStatusView, RunStatusView, StatusView,
};
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang, Plan, PlanHash, schema_tag};
use kitx9_sweep_engine::usecases::status::PlanStateReport;
use kitx9_sweep_engine::{Engine, EngineError};

use crate::cli::StatusArgs;
use crate::output;

pub fn run(engine: &Engine, args: &StatusArgs, lang: Lang) -> ExitCode {
    match execute(engine, args, lang) {
        Ok((view, code)) => {
            output::print_json(&view);
            code
        }
        Err(Failure::Usage(detail)) => {
            output::error(lang, ErrorCode::InvalidArguments, &[("detail", &detail)])
        }
        Err(Failure::Engine(e)) => {
            let detail = e.to_string();
            output::error(
                lang,
                e.code(),
                &[("command", "agent status"), ("detail", &detail)],
            )
        }
    }
}

enum Failure {
    Usage(String),
    Engine(EngineError),
}

impl From<EngineError> for Failure {
    fn from(e: EngineError) -> Self {
        Failure::Engine(e)
    }
}

fn execute(
    engine: &Engine,
    args: &StatusArgs,
    lang: Lang,
) -> Result<(StatusView, ExitCode), Failure> {
    let plan = match (&args.plan, &args.hash) {
        (Some(target), _) => Some(load_target(engine, target)?),
        (None, Some(hash)) => Some(load_hash(engine, hash)?),
        (None, None) => None,
    };
    let Some(plan) = plan else {
        let recent = engine.recent_status()?;
        let view = RecentStatusView {
            schema: schema_tag("status"),
            plans: recent.plans.iter().map(|r| plan_view(r, lang)).collect(),
            runs: recent
                .runs
                .iter()
                .map(|r| RunStatusView {
                    run_id: r.id.clone(),
                    plan_hash: r.plan_hash.clone(),
                    started_at: r.started_at,
                    status: r.status,
                })
                .collect(),
        };
        return Ok((StatusView::Recent(view), ExitCode::Success));
    };
    let report = engine.plan_state(&plan)?;
    match report.state {
        PlanState::Expired => Err(EngineError::PlanExpired.into()),
        PlanState::PendingApproval => Ok((
            StatusView::Plan(plan_view(&report, lang)),
            ExitCode::ApprovalPending,
        )),
        _ => Ok((
            StatusView::Plan(plan_view(&report, lang)),
            ExitCode::Success,
        )),
    }
}

fn plan_view(r: &PlanStateReport, lang: Lang) -> PlanStatusView {
    PlanStatusView::render(
        &r.plan_hash,
        r.state,
        r.expires_at,
        r.approval.as_ref(),
        r.run.as_ref().map(|s| &s.id),
        lang,
    )
}

fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn load_hash(engine: &Engine, hash: &str) -> Result<Plan, Failure> {
    if !is_hash(hash) {
        return Err(Failure::Usage(format!("{hash}: not a plan hash")));
    }
    Ok(engine.load_plan(&PlanHash(hash.to_ascii_lowercase()))?)
}

/// A `--plan` value is a plan file, or a plan hash like `apply --plan`.
fn load_target(engine: &Engine, target: &Path) -> Result<Plan, Failure> {
    // Never follow a link to a plan file.
    match fs::symlink_metadata(target) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => {
            return Err(EngineError::InvalidPlan(format!(
                "{}: not a regular file",
                target.display()
            ))
            .into());
        }
        Err(_) => {
            let s = target.to_string_lossy();
            if is_hash(&s) {
                return load_hash(engine, &s);
            }
            return Err(EngineError::Port(kitx9_sweep_engine::PortError::NotFound(
                target.display().to_string(),
            ))
            .into());
        }
    }
    let text = fs::read_to_string(target)
        .map_err(|e| EngineError::InvalidPlan(format!("{}: {e}", target.display())))?;
    let plan: Plan =
        serde_json::from_str(&text).map_err(|e| EngineError::InvalidPlan(e.to_string()))?;
    if !plan.verify_hash() {
        return Err(EngineError::PlanHashMismatch.into());
    }
    Ok(plan)
}
