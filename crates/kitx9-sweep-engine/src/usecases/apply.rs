//! `apply`: execute an approved plan.
//!
//! Every item is re-verified right before it is touched, the audit record is
//! written first, and only then does the trash move or the native command
//! run. If an audit write fails the whole run stops.

use std::path::Path;

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    ApplyReport, Item, Plan, PlanAction, PlanHash, PlanItem, Run, RunEntry, RunId, RunOutcome,
    RunStatus,
};

use crate::ports::{EntryKind, PortError, ToolInvocation};
use crate::usecases::guard::Guard;
use crate::{Engine, EngineError};

/// Most entries the apply-time protected check looks at per item.
const TREE_WALK_BUDGET: u64 = 5_000_000;

/// Time limit for one native cleanup command.
const NATIVE_TIMEOUT_MS: u64 = 10 * 60 * 1000;

impl Engine {
    /// Applies the stored plan `hash`.
    ///
    /// Returns [`EngineError::ApprovalRequired`] (exit 75) when no valid
    /// approval covers the hash. For each item: re-verify identity, links,
    /// holders and the protected list; write the audit record first; then
    /// trash or run the native command. A run with skipped items reports
    /// status `partial` (exit 3).
    pub fn apply(&self, hash: &PlanHash) -> Result<ApplyReport, EngineError> {
        let plan = self.ports().state.load_plan(hash)?;
        self.apply_plan(&plan)
    }

    /// Applies a plan that is not (necessarily) in the state store, such as
    /// a plan file given on the command line. The hash, expiry and approval
    /// checks are the same as for [`Engine::apply`].
    pub fn apply_plan(&self, plan: &Plan) -> Result<ApplyReport, EngineError> {
        if !plan.verify_hash() {
            return Err(EngineError::PlanHashMismatch);
        }
        let now = self.ports().clock.now();
        if plan.is_expired(now) {
            return Err(EngineError::PlanExpired);
        }
        self.require_approval(plan, now)?;

        let state_dir = self.ports().state.state_dir();
        let guard = self.guard(&state_dir, &[])?;
        let mut run = Run::new(
            RunId(format!("run-{}", now.unix_ms())),
            plan.plan_hash.clone(),
            now,
        );
        let mut freed_now = 0u64;

        self.audit(AuditEvent::RunStarted {
            run_id: run.id.clone(),
            plan_hash: plan.plan_hash.clone(),
        })?;

        for plan_item in &plan.items {
            match self.apply_item(&guard, &run.id, plan_item, &mut freed_now) {
                Ok(entry) => run.entries.push(entry),
                Err(e) => {
                    // The audit trail broke: stop, but keep what was done so
                    // far undoable.
                    run.status = RunStatus::Failed;
                    run.finished_at = Some(self.ports().clock.now());
                    let _ = self.ports().state.save_run(&run);
                    return Err(e);
                }
            }
        }

        let skipped = run.entries.iter().any(|e| {
            matches!(
                e.outcome,
                RunOutcome::Skipped { .. } | RunOutcome::Failed { .. }
            )
        });
        run.status = if skipped {
            RunStatus::Partial
        } else {
            RunStatus::Completed
        };
        run.finished_at = Some(self.ports().clock.now());
        self.ports().state.save_run(&run)?;
        // The run is saved; a failure to log its end must not hide the report.
        let _ = self.audit(AuditEvent::RunFinished {
            run_id: run.id.clone(),
        });
        Ok(ApplyReport::from_run(&run, freed_now))
    }

    fn audit(&self, event: AuditEvent) -> Result<(), EngineError> {
        let record = AuditRecord {
            at: self.ports().clock.now(),
            event,
        };
        self.ports()
            .audit
            .append(&record)
            .map_err(|e| EngineError::AuditUnavailable(e.to_string()))
    }

    /// Re-verifies and applies one item. `Err` only for a failed audit write.
    fn apply_item(
        &self,
        guard: &Guard,
        run_id: &RunId,
        plan_item: &PlanItem,
        freed_now: &mut u64,
    ) -> Result<RunEntry, EngineError> {
        let item = &plan_item.item;
        let path = Path::new(&item.path);
        let entry = |outcome: RunOutcome| RunEntry {
            item_id: item.id.clone(),
            path: item.path.clone(),
            outcome,
        };
        let finish = |entry: RunEntry| -> Result<RunEntry, EngineError> {
            self.audit(AuditEvent::ActionResult {
                run_id: run_id.clone(),
                path: item.path.clone(),
                result: entry.outcome.clone(),
            })?;
            Ok(entry)
        };

        if let Some(outcome) = self.reverify(guard, path, item) {
            return finish(entry(outcome));
        }

        // A native_only rule's paths are never moved, whatever the plan says.
        let native_only = self
            .rules()
            .get(&item.rule)
            .and_then(|r| r.native.as_ref())
            .is_some_and(|n| n.native_only);
        if native_only && matches!(plan_item.action, PlanAction::Trash) {
            return finish(entry(RunOutcome::Failed {
                code: "native_only".into(),
            }));
        }

        let action = match &plan_item.action {
            PlanAction::Trash => "trash".to_owned(),
            PlanAction::NativeCommand { program, .. } => format!("native:{program}"),
        };
        // Audit first: no record, no action.
        self.audit(AuditEvent::ActionIntent {
            run_id: run_id.clone(),
            path: item.path.clone(),
            action,
        })?;

        let outcome = match &plan_item.action {
            PlanAction::Trash => {
                let now = self.ports().clock.now();
                match self
                    .ports()
                    .trash
                    .move_to_trash(path, now, item.bytes.bytes_reclaimable)
                {
                    Ok(ticket) => RunOutcome::Trashed { ticket },
                    Err(e) => RunOutcome::Failed {
                        code: error_code(&e),
                    },
                }
            }
            PlanAction::NativeCommand { program, args } => {
                let invocation = ToolInvocation {
                    program: program.clone(),
                    args: args.clone(),
                    timeout_ms: NATIVE_TIMEOUT_MS,
                };
                match self.ports().tools.run(&invocation) {
                    Ok(out) if out.exit_status == 0 => {
                        *freed_now = freed_now.saturating_add(item.bytes.bytes_reclaimable);
                        RunOutcome::NativeCommandRan { exit_status: 0 }
                    }
                    Ok(out) => RunOutcome::Failed {
                        code: format!("tool_exit_{}", out.exit_status),
                    },
                    Err(e) => RunOutcome::Failed {
                        code: error_code(&e),
                    },
                }
            }
        };
        finish(entry(outcome))
    }

    /// Whether anything below `root` is protected by name or location.
    /// Links are never followed; running out of budget fails closed.
    fn tree_has_protected(&self, guard: &Guard, root: &Path) -> bool {
        let mut stack = vec![root.to_owned()];
        let mut visited = 0u64;
        while let Some(dir) = stack.pop() {
            let entries = match self.ports().fs.read_dir(&dir) {
                Ok(entries) => entries,
                // Gone since the scan: nothing below it can be protected.
                Err(PortError::NotFound(_)) => continue,
                // Unreadable: it might hide something protected, so fail closed.
                Err(_) => return true,
            };
            for e in entries {
                visited += 1;
                if visited > TREE_WALK_BUDGET || guard.protects_entry(&e.path) {
                    return true;
                }
                if e.meta.kind == EntryKind::Dir {
                    stack.push(e.path);
                }
            }
        }
        false
    }

    /// Why the item must be skipped now, if it must. Fails closed: a path
    /// that cannot be inspected is never touched.
    fn reverify(&self, guard: &Guard, path: &Path, item: &Item) -> Option<RunOutcome> {
        let planned = item.identity.as_ref();
        let skip = |reason| Some(RunOutcome::Skipped { reason });
        let meta = match self.ports().fs.symlink_metadata(path) {
            Ok(m) => m,
            Err(PortError::NotFound(_)) => return skip(SkipReason::Missing),
            Err(e) => {
                return Some(RunOutcome::Failed {
                    code: error_code(&e),
                });
            }
        };
        if meta.kind == EntryKind::Link {
            return skip(SkipReason::Link);
        }
        if let Some(p) = planned {
            let now = &meta.identity;
            if (p.device, p.inode, p.size, p.mtime) != (now.device, now.inode, now.size, now.mtime)
            {
                return skip(SkipReason::Changed);
            }
        }
        // The plan file is untrusted, so the flag is only a hint: look inside
        // directories again. A walk that cannot finish counts as protected.
        if item.contains_protected
            || (meta.kind == EntryKind::Dir && self.tree_has_protected(guard, path))
        {
            return skip(SkipReason::Protected);
        }
        match guard.check(path, self.ports().process.as_ref()) {
            Ok(None) => None,
            Ok(Some(v)) => match v {
                crate::usecases::guard::GuardVerdict::Protected(_) => skip(SkipReason::Protected),
                _ => skip(SkipReason::Held),
            },
            // Cannot tell whether a process holds it: treat as held.
            Err(_) => skip(SkipReason::Held),
        }
    }
}

fn error_code(e: &PortError) -> String {
    match e {
        PortError::PermissionDenied(_) => "permission_denied",
        PortError::NotFound(_) => "not_found",
        _ => "io",
    }
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWorld;
    use kitx9_sweep_core::{
        Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Risk, RuleId, Timestamp,
    };

    const PATH: &str = "/home/u/.cache/go-build";

    fn item(w: &FakeWorld, path: &str, rule: &str) -> Item {
        let identity = w.fs.symlink_metadata(Path::new(path)).unwrap().identity;
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new(rule).unwrap(),
            bytes: Bytes {
                bytes_logical: 100,
                bytes_reclaimable: 4096,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            identity: Some(identity),
            selected: true,
        }
    }

    fn setup(paths: &[&str]) -> (FakeWorld, Plan) {
        let w = FakeWorld::new();
        for p in paths {
            w.fs.add_file(format!("{p}/f"), 10);
        }
        let items = paths
            .iter()
            .map(|p| PlanItem {
                item: item(&w, p, "go.build-cache"),
                action: PlanAction::Trash,
            })
            .collect();
        let plan = Plan::new(Os::Linux, w.clock.now(), items);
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

    use crate::ports::{Clock, FileSystem, StateStore};

    #[test]
    fn unapproved_plan_is_pending_and_touches_nothing() {
        let (w, plan) = setup(&[PATH]);
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(matches!(err, EngineError::ApprovalRequired(_)));
        assert_eq!(err.exit_code().code(), 75);
        assert!(w.trash.tickets().is_empty());
        assert!(w.audit.records().is_empty());
    }

    #[test]
    fn expired_approval_is_pending() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.clock
            .set(Timestamp(w.clock.now().unix_ms() + 2 * 3_600_000));
        // The plan itself (24h) is still valid; only the approval expired.
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(matches!(err, EngineError::ApprovalRequired(_)));
    }

    #[test]
    fn approved_plan_trashes_and_reports_pending_trash() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.status, RunStatus::Completed);
        assert_eq!(report.pending_trash, 4096);
        assert_eq!(report.freed_now, 0);
        assert!(report.skipped.is_empty());
        assert!(!w.fs.exists(PATH));
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.entries.len(), 1);
        // Intent is logged before the result.
        let events: Vec<_> = w.audit.records().into_iter().map(|r| r.event).collect();
        assert!(matches!(events[0], AuditEvent::RunStarted { .. }));
        assert!(matches!(events[1], AuditEvent::ActionIntent { .. }));
        assert!(matches!(events[2], AuditEvent::ActionResult { .. }));
    }

    #[test]
    fn changed_file_is_skipped() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.fs.set_mtime(PATH, Timestamp(1));
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.status, RunStatus::Partial);
        assert!(matches!(
            report.skipped[0].outcome,
            RunOutcome::Skipped {
                reason: SkipReason::Changed
            }
        ));
        assert!(w.trash.tickets().is_empty());
        assert!(w.fs.exists(PATH));
    }

    #[test]
    fn held_link_missing_and_protected_are_skipped() {
        let (w, mut plan) = setup(&["/home/u/.cache/a", "/home/u/.cache/b"]);
        w.fs.add_link("/home/u/.cache/c");
        w.fs.add_file("/home/u/.ssh/key", 1);
        let mut extra = |p: &str| {
            plan.items.push(PlanItem {
                item: Item {
                    identity: None,
                    ..item(&w, "/home/u/.cache/a", "go.build-cache")
                },
                action: PlanAction::Trash,
            });
            plan.items.last_mut().unwrap().item.path = p.to_owned();
        };
        extra("/home/u/.cache/c");
        extra("/home/u/.cache/gone");
        extra("/home/u/.ssh/key");
        plan.plan_hash = plan.compute_hash();
        approve(&w, &plan);
        w.process.hold("/home/u/.cache/a/f", 42, "foo");
        let report = w.engine.apply_plan(&plan).unwrap();
        let reasons: Vec<_> = report
            .skipped
            .iter()
            .map(|e| match &e.outcome {
                RunOutcome::Skipped { reason } => reason.clone(),
                o => panic!("{o:?}"),
            })
            .collect();
        assert_eq!(
            reasons,
            [
                SkipReason::Held,
                SkipReason::Link,
                SkipReason::Missing,
                SkipReason::Protected
            ]
        );
        // The untouched item `b` was still trashed: partial success.
        assert_eq!(report.status, RunStatus::Partial);
        assert_eq!(w.trash.tickets().len(), 1);
    }

    #[test]
    fn ancestor_is_skipped_when_a_held_or_protected_path_appears_after_planning() {
        let (w, plan) = setup(&["/home/u/.cache/a"]);
        approve(&w, &plan);
        w.fs.add_file("/home/u/.cache/a/deep/x", 1);
        w.process.hold("/home/u/.cache/a/deep/x", 9, "late");
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.skipped.len(), 1);
        assert!(w.trash.tickets().is_empty());

        // A protected path inside the planned directory.
        let (w, plan) = setup(&["/home/u"]);
        approve(&w, &plan);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(
            report.skipped[0].outcome,
            RunOutcome::Skipped {
                reason: SkipReason::Protected
            }
        );
        assert!(w.trash.tickets().is_empty());
    }

    #[test]
    fn audit_failure_stops_before_any_trash_call() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.audit.set_failing(true);
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(matches!(err, EngineError::AuditUnavailable(_)));
        assert!(w.trash.tickets().is_empty());
        assert!(w.fs.exists(PATH));
    }

    #[test]
    fn native_only_paths_are_never_moved() {
        let w = FakeWorld::new();
        let path = "/home/u/.local/share/containers/disk";
        w.fs.add_file(path, 10);
        let rule = w
            .engine
            .rules()
            .all()
            .iter()
            .find(|r| r.native.as_ref().is_some_and(|n| n.native_only))
            .expect("a native_only rule exists")
            .id
            .clone();
        let native = w.engine.rules().get(&rule).unwrap().native.clone().unwrap();
        let mut it = item(&w, path, rule.as_str());
        it.identity = None;
        let mk = |action| PlanItem {
            item: it.clone(),
            action,
        };
        let plan = Plan::new(
            Os::Linux,
            w.clock.now(),
            vec![
                mk(PlanAction::Trash),
                mk(PlanAction::NativeCommand {
                    program: native.program.clone(),
                    args: native.args.clone(),
                }),
            ],
        );
        approve(&w, &plan);
        let args: Vec<&str> = native.args.iter().map(String::as_str).collect();
        w.tools.respond(&native.program, &args, 0, "");
        let report = w.engine.apply_plan(&plan).unwrap();
        assert!(w.trash.tickets().is_empty());
        assert!(w.fs.exists(path));
        assert_eq!(w.tools.calls().len(), 1);
        assert_eq!(report.freed_now, 4096);
        assert_eq!(report.pending_trash, 0);
        assert!(matches!(
            &report.skipped[0].outcome,
            RunOutcome::Failed { code } if code == "native_only"
        ));
    }

    #[test]
    fn tampered_plan_is_rejected() {
        let (w, mut plan) = setup(&[PATH]);
        approve(&w, &plan);
        plan.items.clear();
        assert!(matches!(
            w.engine.apply_plan(&plan),
            Err(EngineError::PlanHashMismatch)
        ));
    }

    /// A hand-built plan holding a user-data folder with a protected `.env`
    /// inside is refused, whether or not the plan carries the flag.
    #[test]
    fn user_data_item_with_protected_content_is_refused() {
        use crate::usecases::scan::ScanRequest;
        let archives = "/Users/u/Library/Developer/Xcode/Archives";
        for flagged in [true, false] {
            let w = FakeWorld::macos();
            w.fs.add_file(format!("{archives}/x/app.xcarchive"), 5000);
            w.fs.add_file(format!("{archives}/x/.env"), 10);
            let mut found = w
                .engine
                .scan(&ScanRequest::default())
                .unwrap()
                .into_iter()
                .find(|i| i.path == archives)
                .unwrap();
            assert_eq!(found.risk, Risk::UserData);
            assert!(found.contains_protected);
            found.contains_protected = flagged;
            let plan = Plan::new(
                Os::Macos,
                w.clock.now(),
                vec![PlanItem {
                    item: found,
                    action: PlanAction::Trash,
                }],
            );
            approve(&w, &plan);
            let report = w.engine.apply_plan(&plan).unwrap();
            assert_eq!(
                report.skipped[0].outcome,
                RunOutcome::Skipped {
                    reason: SkipReason::Protected
                },
                "flagged={flagged}"
            );
            assert!(w.trash.tickets().is_empty());
        }
    }
}
