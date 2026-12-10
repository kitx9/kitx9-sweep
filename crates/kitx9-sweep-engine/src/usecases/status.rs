//! `agent status`: the lifecycle state of a plan, read-only.
//!
//! The state follows [`Engine::plan_status`], the one rule every surface
//! uses: a plan whose approval a run used up is `applied`, `partly_applied`
//! or `undone`, by the status of that run; otherwise it is `expired`,
//! `approved` or `pending_approval`. Nothing here approves, applies or
//! writes.

use std::collections::HashMap;

use kitx9_sweep_core::output::PlanState;
use kitx9_sweep_core::{Approval, ApprovedBy, Plan, PlanHash, RunId, RunStatus};

use crate::usecases::plan::PlanStatus;
use crate::usecases::runs::RunSummary;
use crate::{Engine, EngineError};

/// How many recent plans and runs the overview lists.
pub const RECENT_LIMIT: usize = 10;

/// One plan's state with the records that explain it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanStateReport {
    pub plan_hash: PlanHash,
    pub state: PlanState,
    pub expires_at: kitx9_sweep_core::Timestamp,
    /// The approval, when the plan is approved or was applied.
    pub approval: Option<Approval>,
    /// The run that used the plan's approval up, when one did.
    pub run: Option<RunSummary>,
}

/// The most recent plans (newest first) and runs (newest first).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentStatus {
    pub plans: Vec<PlanStateReport>,
    pub runs: Vec<RunSummary>,
}

impl Engine {
    /// The state of `plan`.
    pub fn plan_state(&self, plan: &Plan) -> Result<PlanStateReport, EngineError> {
        let runs = self.list_runs()?;
        let applied = self.applied_runs()?;
        Ok(self.plan_state_in(plan, &runs, &applied))
    }

    fn plan_state_in(
        &self,
        plan: &Plan,
        runs: &[RunSummary],
        applied: &HashMap<PlanHash, RunId>,
    ) -> PlanStateReport {
        let now = self.ports().clock.now();
        let (state, approval, run) = match self.plan_status_at(plan, now, applied) {
            PlanStatus::Pending => (PlanState::PendingApproval, None, None),
            PlanStatus::Expired => (PlanState::Expired, None, None),
            PlanStatus::Approved(a) => (PlanState::Approved, Some(a), None),
            PlanStatus::Applied(run_id) => {
                let run = runs.iter().find(|r| r.id == run_id).cloned();
                let state = match run.as_ref().map(|r| r.status) {
                    Some(RunStatus::Partial | RunStatus::Failed) => PlanState::PartlyApplied,
                    Some(RunStatus::Undone) => PlanState::Undone,
                    Some(RunStatus::Completed) | None => PlanState::Applied,
                };
                // Approval records are kept for plans that ran: show who
                // approved. A run the auto-approve policy let happen has no
                // approval record; its own record says so.
                let approval = self
                    .ports()
                    .state
                    .load_approval(&plan.plan_hash)
                    .ok()
                    .flatten()
                    .or_else(|| {
                        let r = run.as_ref()?;
                        (r.approved_by == Some(ApprovedBy::Policy)).then(|| {
                            Approval::new(
                                plan.plan_hash.clone(),
                                ApprovedBy::Policy,
                                r.started_at,
                                plan.expires_at,
                            )
                        })
                    });
                (state, approval, run)
            }
        };
        PlanStateReport {
            plan_hash: plan.plan_hash.clone(),
            state,
            expires_at: plan.expires_at,
            approval,
            run,
        }
    }

    /// The [`RECENT_LIMIT`] newest plans and runs.
    pub fn recent_status(&self) -> Result<RecentStatus, EngineError> {
        let runs = self.list_runs()?;
        let applied = self.applied_runs()?;
        let mut plans = Vec::new();
        for summary in self.list_plans()?.into_iter().take(RECENT_LIMIT) {
            let Ok(plan) = self.load_plan(&summary.plan_hash) else {
                continue;
            };
            plans.push(self.plan_state_in(&plan, &runs, &applied));
        }
        Ok(RecentStatus {
            plans,
            runs: runs.into_iter().take(RECENT_LIMIT).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::{
        ApprovedBy, Bytes, Category, Item, ItemId, Os, PlanAction, PlanItem, Risk, RuleId, Run,
        RunEntry, RunId, RunOutcome, Timestamp,
    };

    use super::*;
    use crate::ports::{Clock, StateStore};
    use crate::testing::FakeWorld;

    fn plan_at(created: Timestamp, path: &str) -> Plan {
        let item = Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("python.pip-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 10,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        };
        Plan::new(
            Os::Linux,
            created,
            vec![PlanItem {
                item,
                action: PlanAction::Trash,
            }],
        )
    }

    fn approve(w: &FakeWorld, plan: &Plan) {
        let now = w.clock.now();
        w.state
            .save_approval(&Approval::new(
                plan.plan_hash.clone(),
                ApprovedBy::Tty,
                now,
                plan.expires_at,
            ))
            .unwrap();
    }

    fn run_of(plan: &Plan, id: &str, status: RunStatus, at: Timestamp) -> Run {
        let mut run = Run::new(RunId(id.into()), plan.plan_hash.clone(), at);
        run.status = status;
        // The run acted on the item, so it used the approval up.
        run.entries.push(RunEntry {
            item_id: plan.items[0].item.id.clone(),
            path: plan.items[0].item.path.clone(),
            outcome: RunOutcome::NativeCommandRan { exit_status: 0 },
        });
        run
    }

    #[test]
    fn pending_then_approved() {
        let w = FakeWorld::new();
        let plan = plan_at(w.clock.now(), "/a");
        w.state.save_plan(&plan).unwrap();
        let r = w.engine.plan_state(&plan).unwrap();
        assert_eq!(r.state, PlanState::PendingApproval);
        assert!(r.approval.is_none() && r.run.is_none());
        approve(&w, &plan);
        let r = w.engine.plan_state(&plan).unwrap();
        assert_eq!(r.state, PlanState::Approved);
        assert_eq!(r.approval.unwrap().by, ApprovedBy::Tty);
    }

    #[test]
    fn expired_when_past_expiry_and_never_run() {
        let w = FakeWorld::new();
        let plan = plan_at(Timestamp(0), "/a");
        approve(&w, &plan);
        assert!(plan.is_expired(w.clock.now()));
        let r = w.engine.plan_state(&plan).unwrap();
        assert_eq!(r.state, PlanState::Expired);
        assert!(r.approval.is_none());
    }

    #[test]
    fn run_status_decides_applied_partly_applied_and_undone() {
        for (status, want) in [
            (RunStatus::Completed, PlanState::Applied),
            (RunStatus::Partial, PlanState::PartlyApplied),
            (RunStatus::Failed, PlanState::PartlyApplied),
            (RunStatus::Undone, PlanState::Undone),
        ] {
            let w = FakeWorld::new();
            let plan = plan_at(w.clock.now(), "/a");
            w.state.save_plan(&plan).unwrap();
            approve(&w, &plan);
            w.state
                .save_run(&run_of(&plan, "r1", status, w.clock.now()))
                .unwrap();
            let r = w.engine.plan_state(&plan).unwrap();
            assert_eq!(r.state, want, "{status:?}");
            assert_eq!(r.run.unwrap().id, RunId("r1".into()));
            assert!(r.approval.is_some());
        }
    }

    #[test]
    fn a_failed_run_that_did_nothing_leaves_the_plan_approved_as_plan_status_says() {
        let w = FakeWorld::new();
        let plan = plan_at(w.clock.now(), "/a");
        w.state.save_plan(&plan).unwrap();
        approve(&w, &plan);
        let mut run = Run::new(RunId("r1".into()), plan.plan_hash.clone(), w.clock.now());
        run.status = RunStatus::Failed;
        w.state.save_run(&run).unwrap();
        let r = w.engine.plan_state(&plan).unwrap();
        assert_eq!(r.state, PlanState::Approved);
        assert!(r.run.is_none());
        assert!(matches!(
            w.engine.plan_status(&plan).unwrap(),
            PlanStatus::Approved(_)
        ));
    }

    #[test]
    fn an_applied_plan_stays_applied_after_its_expiry() {
        let w = FakeWorld::new();
        let plan = plan_at(Timestamp(0), "/a");
        w.state
            .save_run(&run_of(&plan, "r1", RunStatus::Completed, Timestamp(5)))
            .unwrap();
        assert_eq!(
            w.engine.plan_state(&plan).unwrap().state,
            PlanState::Applied
        );
    }

    #[test]
    fn the_newest_run_wins() {
        let w = FakeWorld::new();
        let plan = plan_at(w.clock.now(), "/a");
        w.state
            .save_run(&run_of(&plan, "r1", RunStatus::Undone, Timestamp(1)))
            .unwrap();
        w.state
            .save_run(&run_of(&plan, "r2", RunStatus::Completed, Timestamp(2)))
            .unwrap();
        let r = w.engine.plan_state(&plan).unwrap();
        assert_eq!(
            (r.state, r.run.unwrap().id),
            (PlanState::Applied, RunId("r2".into()))
        );
    }

    #[test]
    fn recent_status_lists_at_most_ten_of_each_and_changes_nothing() {
        let w = FakeWorld::new();
        let now = w.clock.now();
        for i in 0..12 {
            let plan = plan_at(now.plus_ms(i), &format!("/p{i}"));
            w.state.save_plan(&plan).unwrap();
            w.state
                .save_run(&run_of(
                    &plan,
                    &format!("r{i:02}"),
                    RunStatus::Completed,
                    now.plus_ms(i),
                ))
                .unwrap();
        }
        let before = (w.state.list_plans().unwrap(), w.state.list_runs().unwrap());
        let recent = w.engine.recent_status().unwrap();
        assert_eq!((recent.plans.len(), recent.runs.len()), (10, 10));
        assert_eq!(recent.runs[0].id, RunId("r11".into()));
        assert!(recent.plans.iter().all(|p| p.state == PlanState::Applied));
        assert_eq!(
            before,
            (w.state.list_plans().unwrap(), w.state.list_runs().unwrap())
        );
    }
}
