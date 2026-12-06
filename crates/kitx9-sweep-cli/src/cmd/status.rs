//! `agent status`: read-only state of one plan, or of the recent plans and
//! runs. Always JSON. It never approves, applies or writes.
//!
//! Exit codes: 0 approved, applied, undone or partly applied (and the
//! overview); 75 waiting for approval; 1 the plan does not exist or has
//! expired, with the error `code` saying which.

use std::path::Path;

use kitx9_sweep_core::output::{
    PlanState, PlanStatusView, PolicyStateView, RecentStatusView, RunStatusView, StatusView,
};
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang, Plan, PlanHash, schema_tag};
use kitx9_sweep_engine::usecases::status::PlanStateReport;
use kitx9_sweep_engine::{Engine, EngineError};

use crate::cli::StatusArgs;
use crate::output;
use crate::plan_file::{Target, is_plan_hash, load_plan_target};

pub fn run(engine: &Engine, args: &StatusArgs, lang: Lang) -> ExitCode {
    match execute(engine, args, lang) {
        Ok((view, code)) => {
            output::print_json(&view);
            code
        }
        Err(Failure::Usage(detail)) => {
            output::error(lang, ErrorCode::InvalidArguments, &[("detail", &detail)])
        }
        Err(Failure::Engine(e)) => output::engine_error(lang, &e),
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
        let auto_approve = engine.policy_status().view(lang);
        let view = RecentStatusView {
            schema: schema_tag("status"),
            plans: recent
                .plans
                .iter()
                .map(|r| plan_view(r, auto_approve.clone(), lang))
                .collect(),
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
            auto_approve,
        };
        return Ok((StatusView::Recent(view), ExitCode::Success));
    };
    let report = engine.plan_state(&plan)?;
    let auto_approve = engine.policy_status().view(lang);
    match report.state {
        PlanState::Expired => Err(EngineError::PlanExpired.into()),
        PlanState::PendingApproval => Ok((
            StatusView::Plan(plan_view(&report, auto_approve, lang)),
            ExitCode::ApprovalPending,
        )),
        _ => Ok((
            StatusView::Plan(plan_view(&report, auto_approve, lang)),
            ExitCode::Success,
        )),
    }
}

fn plan_view(r: &PlanStateReport, auto_approve: PolicyStateView, lang: Lang) -> PlanStatusView {
    PlanStatusView::render(
        &r.plan_hash,
        r.state,
        r.expires_at,
        r.approval.as_ref(),
        r.run.as_ref().map(|s| &s.id),
        auto_approve,
        lang,
    )
}

fn load_hash(engine: &Engine, hash: &str) -> Result<Plan, Failure> {
    if !is_plan_hash(hash) {
        return Err(Failure::Usage(format!("{hash}: not a plan hash")));
    }
    Ok(engine.load_plan(&PlanHash(hash.to_owned()))?)
}

/// A `--plan` value is a plan file, or a plan hash like `apply --plan`.
fn load_target(engine: &Engine, target: &Path) -> Result<Plan, Failure> {
    let plan = match load_plan_target(target)? {
        Target::Plan(plan) => *plan,
        Target::Hash(hash) => return load_hash(engine, hash.as_str()),
    };
    if !plan.verify_hash() {
        return Err(EngineError::PlanHashMismatch.into());
    }
    Ok(plan)
}
