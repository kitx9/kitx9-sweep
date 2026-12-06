//! `runs`: list past runs and inspect a single run's entries.

use kitx9_sweep_core::{
    ApprovedBy, PlanHash, Run, RunEntry, RunId, RunOutcome, RunStatus, Timestamp,
};

use crate::{Engine, EngineError};

/// Summary of a single run, as shown by `runs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunSummary {
    pub id: RunId,
    pub started_at: Timestamp,
    pub finished_at: Option<Timestamp>,
    pub plan_hash: PlanHash,
    pub approved_by: Option<ApprovedBy>,
    pub items: u64,
    pub freed: u64,
    pub pending_trash: u64,
    pub status: RunStatus,
    pub undone: bool,
}

/// Detailed view of a single run, as shown by `runs show <id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunDetail {
    pub summary: RunSummary,
    pub entries: Vec<RunEntry>,
}

impl Engine {
    /// Lists all recorded runs, newest first.
    pub fn list_runs(&self) -> Result<Vec<RunSummary>, EngineError> {
        let ids = self.ports().state.list_runs()?;
        let mut summaries = Vec::with_capacity(ids.len());
        for id in ids {
            let run = self.ports().state.load_run(&id)?;
            summaries.push(self.summarize_run(&run));
        }
        summaries.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(summaries)
    }

    /// Loads one run and its per-entry outcomes.
    pub fn show_run(&self, run_id: &RunId) -> Result<RunDetail, EngineError> {
        let run = self.ports().state.load_run(run_id)?;
        let summary = self.summarize_run(&run);
        Ok(RunDetail {
            summary,
            entries: run.entries,
        })
    }

    pub(crate) fn summarize_run(&self, run: &Run) -> RunSummary {
        let approved_by = self
            .ports()
            .state
            .load_approval(&run.plan_hash)
            .ok()
            .flatten()
            .map(|a| a.by);

        let plan = self.ports().state.load_plan(&run.plan_hash).ok();
        let freed: u64 = run
            .entries
            .iter()
            .filter_map(|e| match &e.outcome {
                RunOutcome::NativeCommandRan { exit_status: 0 } => plan.as_ref().and_then(|p| {
                    p.items
                        .iter()
                        .find(|pi| pi.item.id == e.item_id)
                        .map(|pi| pi.item.bytes.bytes_reclaimable)
                }),
                _ => None,
            })
            .sum();

        let undone = run.status == RunStatus::Undone;
        let pending_trash: u64 = if undone {
            0
        } else {
            run.entries
                .iter()
                .filter_map(|e| match &e.outcome {
                    RunOutcome::Trashed { ticket } => Some(ticket.bytes_reclaimable),
                    _ => None,
                })
                .sum()
        };

        RunSummary {
            id: run.id.clone(),
            started_at: run.started_at,
            finished_at: run.finished_at,
            plan_hash: run.plan_hash.clone(),
            approved_by,
            items: run.entries.len() as u64,
            freed,
            pending_trash,
            status: run.status,
            undone,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kitx9_sweep_core::{
        Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Plan, PlanAction, PlanHash,
        PlanItem, Risk, RuleId, Run, RunEntry, RunId, RunOutcome, RunStatus,
    };

    use crate::PortError;
    use crate::ports::{Clock, StateStore, Trash};
    use crate::testing::FakeWorld;

    #[test]
    fn list_runs_and_show_run_return_metadata_and_entries() {
        let w = FakeWorld::new();
        let t0 = w.clock.now();

        let item_native = Item {
            id: ItemId("native-1".into()),
            path: "/home/u/go/pkg/mod".into(),
            category: Category::Go,
            risk: Risk::Redownload,
            bytes: Bytes {
                bytes_logical: 4096,
                bytes_reclaimable: 4096,
                estimate: false,
            },
            reason_key: "rule.go.mod-cache.reason".into(),
            cost_key: Some("rule.go.mod-cache.cost".into()),
            rule: RuleId::new("go.mod-cache").unwrap(),
            held_by: vec![],
            contains_protected: false,
            selected: true,
            identity: None,
        };
        let plan = Plan::new(
            Os::Linux,
            t0,
            vec![PlanItem {
                item: item_native,
                action: PlanAction::NativeCommand {
                    program: "go".into(),
                    args: vec!["clean".into(), "-modcache".into()],
                },
            }],
        );
        w.state.save_plan(&plan).unwrap();
        let approval = Approval::new(
            plan.plan_hash.clone(),
            ApprovedBy::Tty,
            t0,
            t0.plus_hours(24),
        );
        w.state.save_approval(&approval).unwrap();

        w.fs.add_file("/home/u/.cache/a", 1024);
        let ticket = w
            .trash
            .move_to_trash(Path::new("/home/u/.cache/a"), t0, 1024)
            .unwrap();

        let mut run1 = Run::new(RunId("run-1".into()), plan.plan_hash.clone(), t0);
        run1.entries.push(RunEntry {
            item_id: ItemId("trashed-1".into()),
            path: "/home/u/.cache/a".into(),
            outcome: RunOutcome::Trashed { ticket },
        });
        run1.entries.push(RunEntry {
            item_id: ItemId("native-1".into()),
            path: "/home/u/go/pkg/mod".into(),
            outcome: RunOutcome::NativeCommandRan { exit_status: 0 },
        });
        run1.finished_at = Some(t0);
        w.state.save_run(&run1).unwrap();

        w.clock.advance_hours(1);
        let t1 = w.clock.now();
        let mut run2 = Run::new(RunId("run-2".into()), PlanHash("c".repeat(64)), t1);
        run2.status = RunStatus::Undone;
        w.state.save_run(&run2).unwrap();

        let list = w.engine.list_runs().unwrap();
        assert_eq!(list.len(), 2);
        // Newest first.
        assert_eq!(list[0].id, RunId("run-2".into()));
        assert!(list[0].undone);
        assert_eq!(list[0].approved_by, None);
        assert_eq!(list[0].pending_trash, 0);

        assert_eq!(list[1].id, RunId("run-1".into()));
        assert!(!list[1].undone);
        assert_eq!(list[1].approved_by, Some(ApprovedBy::Tty));
        assert_eq!(list[1].items, 2);
        assert_eq!(list[1].freed, 4096);
        assert_eq!(list[1].pending_trash, 1024);

        let detail = w.engine.show_run(&RunId("run-1".into())).unwrap();
        assert_eq!(detail.summary, list[1]);
        assert_eq!(detail.entries.len(), 2);
    }

    #[test]
    fn show_run_missing_returns_not_found() {
        let w = FakeWorld::new();
        let err = w.engine.show_run(&RunId("nope".into())).unwrap_err();
        assert!(matches!(
            err,
            crate::EngineError::Port(PortError::NotFound(_))
        ));
    }
}
