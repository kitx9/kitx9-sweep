//! `runs`: list past runs and inspect a single run's entries.

use kitx9_sweep_core::{Run, RunId, RunOutcome, RunStatus};

use crate::{Engine, EngineError, PortError};

/// Summary of a single run, as shown by `runs`: the core JSON view.
pub use kitx9_sweep_core::output::RunSummaryView as RunSummary;

/// Detailed view of a single run, as shown by `runs show <id>`.
pub use kitx9_sweep_core::output::RunDetailView as RunDetail;

/// A run file that could not be read and was left out.
pub use kitx9_sweep_core::output::SkippedRunView as SkippedRun;

/// Recorded runs, newest first, and the run files that could not be read.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RunListing {
    pub runs: Vec<RunSummary>,
    pub skipped: Vec<SkippedRun>,
}

/// Every run that could be read, and the ones that could not.
pub(crate) struct RunScan {
    pub runs: Vec<Run>,
    pub skipped: Vec<SkippedRun>,
}

impl Engine {
    /// Reads every run file. A file that cannot be read (corrupt, a link,
    /// unreadable) goes in `skipped`; a run that vanished between listing and
    /// reading is ignored. Only a store that cannot be listed is an error.
    pub(crate) fn scan_runs(&self) -> Result<RunScan, EngineError> {
        let state = &self.ports().state;
        let mut scan = RunScan {
            runs: Vec::new(),
            skipped: Vec::new(),
        };
        for id in state.list_runs()? {
            match state.load_run(&id) {
                Ok(run) => scan.runs.push(run),
                Err(PortError::NotFound(_)) => {}
                Err(_) => {
                    let file = state
                        .run_path(&id)
                        .map_or_else(|| id.0.clone(), |p| p.display().to_string());
                    scan.skipped.push(SkippedRun { id, file });
                }
            }
        }
        Ok(scan)
    }

    /// Lists all recorded runs, newest first. Run files that cannot be read
    /// are left out; [`Engine::list_runs_report`] also names them.
    pub fn list_runs(&self) -> Result<Vec<RunSummary>, EngineError> {
        Ok(self.list_runs_report()?.runs)
    }

    /// Like [`Engine::list_runs`], and also returns the run files that could
    /// not be read.
    pub fn list_runs_report(&self) -> Result<RunListing, EngineError> {
        let scan = self.scan_runs()?;
        let mut runs: Vec<RunSummary> = scan.runs.iter().map(|r| self.summarize_run(r)).collect();
        runs.sort_by(|a, b| {
            b.started_at
                .cmp(&a.started_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(RunListing {
            runs,
            skipped: scan.skipped,
        })
    }

    /// Loads one run and its per-entry outcomes.
    pub fn show_run(&self, run_id: &RunId) -> Result<RunDetail, EngineError> {
        let run = self.ports().state.load_run(run_id)?;
        let summary = self.summarize_run(&run);
        Ok(RunDetail::new(summary, run.entries))
    }

    pub(crate) fn summarize_run(&self, run: &Run) -> RunSummary {
        // Runs since `run@4` say who approved them; older ones are looked up
        // in the approval record.
        let approved_by = run.approved_by.or_else(|| {
            self.ports()
                .state
                .load_approval(&run.plan_hash)
                .ok()
                .flatten()
                .map(|a| a.by)
        });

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
        // Only what is still in the trash: restored, purged, gone and
        // skipped entries are not pending.
        let pending_trash: u64 = if undone { 0 } else { run.pending_trash() };

        RunSummary {
            id: run.id.clone(),
            started_at: run.started_at,
            finished_at: run.finished_at,
            plan_hash: run.plan_hash.clone(),
            approved_by,
            approval_method: run.approval_method,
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
            last_used_ms: None,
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

    #[test]
    fn unreadable_runs_are_skipped_and_reported() {
        let w = FakeWorld::new();
        w.state
            .save_run(&Run::new(
                RunId("run-ok".into()),
                PlanHash("a".repeat(64)),
                w.clock.now(),
            ))
            .unwrap();
        w.state.add_unreadable_run("run-bad");
        let listing = w.engine.list_runs_report().unwrap();
        assert_eq!(listing.runs.len(), 1);
        assert_eq!(listing.runs[0].id.0, "run-ok");
        assert_eq!(
            listing.skipped,
            vec![super::SkippedRun {
                id: RunId("run-bad".into()),
                file: "run-bad".into()
            }]
        );
        assert_eq!(w.engine.list_runs().unwrap().len(), 1);
    }
}
