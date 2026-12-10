//! `apply`: execute an approved plan.
//!
//! Every item is re-verified right before it is touched, the audit record is
//! written first, and only then does the trash move or the native command
//! run. If an audit write fails the whole run stops.

use std::path::Path;

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    ApplyReport, ApprovalMethod, ApprovedBy, Item, Lang, PendingApproval, Plan, PlanAction,
    PlanHash, PlanItem, PolicyHash, Run, RunEntry, RunId, RunOutcome, RunStatus, Timestamp,
};

use kitx9_sweep_rules::Scope;

use crate::ports::{EntryKind, PortError, ToolInvocation};
use crate::usecases::condition::Conditions;
use crate::usecases::guard::Guard;
use crate::usecases::scan::has_marker_on_disk;
use crate::{Engine, EngineError};

/// Most entries the apply-time protected check looks at per item.
const TREE_WALK_BUDGET: u64 = 5_000_000;

/// Time limit for one native cleanup command.
const NATIVE_TIMEOUT_MS: u64 = 10 * 60 * 1000;

/// What applying a stored plan led to, for human surfaces: a run, or the
/// `pending@1` document when no valid approval covers the plan. Waiting
/// for approval is not a failure, so it is not an error here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyOutcome {
    Applied(ApplyReport),
    PendingApproval(PendingApproval),
}

/// What let an apply go ahead.
enum Authority {
    /// A human approval record for this plan, and how it was given.
    Human(ApprovedBy, Option<ApprovalMethod>),
    /// The auto-approve policy with this hash covered the plan.
    Policy(PolicyHash),
}

impl Engine {
    /// [`Engine::apply`], with "waiting for approval" as an
    /// [`ApplyOutcome::PendingApproval`] instead of an error. The policy gap
    /// texts are in English; call [`PendingApproval::localized`] for
    /// another language.
    pub fn apply_or_pending(&self, hash: &PlanHash) -> Result<ApplyOutcome, EngineError> {
        match self.apply(hash) {
            Ok(report) => Ok(ApplyOutcome::Applied(report)),
            Err(e) => match e.pending(Lang::En) {
                Some(doc) => Ok(ApplyOutcome::PendingApproval(doc)),
                None => Err(e),
            },
        }
    }

    /// Applies the stored plan `hash`.
    ///
    /// Runs when a valid human approval covers the hash, or else when the
    /// auto-approve policy covers the plan (ADR 0010); the run then records
    /// `approved_by: policy`, the policy hash and `auto`, and the audit log
    /// gets a `plan_approved` record by `policy` before the run starts.
    /// Otherwise returns [`EngineError::PendingApproval`] (exit 75) with
    /// why the policy did not cover it. For each item: re-verify identity, links,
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
    ///
    /// Refuses, before anything is touched: a plan whose items are not what
    /// their rules target on this system (path, category, risk, reason), or
    /// whose actions or totals differ from what the rules give
    /// ([`EngineError::InvalidPlan`]), and a plan that already has a run
    /// ([`EngineError::PlanAlreadyApplied`]). When the policy, not a human,
    /// approves, every item is also derived again from disk through its rule
    /// ([`Engine::policy_coverage`]).
    pub fn apply_plan(&self, plan: &Plan) -> Result<ApplyReport, EngineError> {
        self.apply_plan_observed(plan, &|_| {})
    }

    /// [`Engine::apply_plan`], telling `observe` about each item once its
    /// outcome is on disk, so a surface can show how far the run is.
    pub fn apply_plan_observed(
        &self,
        plan: &Plan,
        observe: &dyn Fn(&RunEntry),
    ) -> Result<ApplyReport, EngineError> {
        if !plan.verify_hash() {
            return Err(EngineError::PlanHashMismatch);
        }
        let now = self.ports().clock.now();
        if plan.is_expired(now) {
            return Err(EngineError::PlanExpired);
        }
        self.check_plan_rules(plan)?;
        // One apply of a plan at a time. The lock is held until this
        // function returns, which is after the run is saved, so a second
        // apply either waits out (refuses on) the lock or sees the run.
        let _lock = self
            .ports()
            .state
            .lock_plan(&plan.plan_hash)
            .map_err(|e| match e {
                PortError::Locked(_) => EngineError::PlanApplyInProgress(plan.plan_hash.clone()),
                other => EngineError::Port(other),
            })?;
        // One approval, one apply: after a run (even one undone since), the
        // plan needs a new plan and a new approval.
        self.ensure_not_applied(plan)?;
        let authority = self.authority(plan, now)?;

        let guard = self.active_guard()?;
        // Rule conditions are checked once per folder, before the first item
        // of that folder is touched, so moving one entry does not change the
        // verdict for its siblings.
        let conditions = Conditions::new(self.ports().fs.as_ref(), self.os(), self.vars());
        let mut run = Run::new(self.new_run_id(now), plan.plan_hash.clone(), now);
        // Saved as failed until it finishes: an apply killed partway through
        // leaves a run that undo and purge can use.
        run.status = RunStatus::Failed;
        let mut freed_now = 0u64;

        match authority {
            Authority::Human(by, method) => {
                run.approved_by = Some(by);
                run.approval_method = method;
            }
            Authority::Policy(policy_hash) => {
                // Audit first: the record of the automatic approval comes
                // before anything is touched.
                self.audit(AuditEvent::PlanApproved {
                    plan_hash: plan.plan_hash.clone(),
                    by: ApprovedBy::Policy,
                    policy_hash: Some(policy_hash.clone()),
                    method: None,
                })?;
                // Like `approve`, keep the plan (it may come from a file) so
                // `runs` and `agent status` can find it by hash.
                self.ports().state.save_plan(plan)?;
                run.approved_by = Some(ApprovedBy::Policy);
                run.policy_hash = Some(policy_hash);
                run.auto = true;
            }
        }

        self.audit(AuditEvent::RunStarted {
            run_id: run.id.clone(),
            plan_hash: plan.plan_hash.clone(),
        })?;
        // No record of the run, no action.
        self.ports().state.save_run(&run)?;

        for plan_item in &plan.items {
            let result = self.apply_item(&guard, &conditions, &run.id, plan_item, &mut freed_now);
            let stop = match result {
                Ok(entry) => {
                    run.entries.push(entry);
                    None
                }
                // The audit trail broke: stop, but keep what was done so far
                // undoable.
                Err(e) => Some(e),
            };
            if let Some(e) = stop {
                run.finished_at = Some(self.ports().clock.now());
                let _ = self.ports().state.save_run(&run);
                return Err(e);
            }
            // Every entry is on disk before the next item is touched. If the
            // run cannot be recorded, stop: an untracked trash move could be
            // neither undone nor purged.
            self.ports().state.save_run(&run)?;
            if let Some(entry) = run.entries.last() {
                observe(entry);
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

    /// A human approval of `plan`, or else the auto-approve policy, or the
    /// `pending@1` error naming why the policy did not cover it.
    fn authority(&self, plan: &Plan, now: Timestamp) -> Result<Authority, EngineError> {
        if let Ok(approval) = self.require_approval(plan, now) {
            return Ok(Authority::Human(approval.by, approval.method));
        }
        match self.policy_coverage_at(plan, now) {
            Ok(hash) => Ok(Authority::Policy(hash)),
            Err(policy_gaps) => Err(EngineError::PendingApproval {
                plan_hash: plan.plan_hash.clone(),
                policy_gaps,
            }),
        }
    }

    /// A run id no stored run has: `run-<unix ms>-<8 hex digits>`. The time
    /// prefix keeps ids readable and sortable; the suffix keeps two applies in
    /// the same millisecond (in one process or two) apart.
    fn new_run_id(&self, now: Timestamp) -> RunId {
        let make = || RunId(format!("run-{}-{:08x}", now.unix_ms(), run_id_suffix()));
        for _ in 0..16 {
            let id = make();
            if matches!(
                self.ports().state.load_run(&id),
                Err(PortError::NotFound(_))
            ) {
                return id;
            }
        }
        // The store keeps answering with something other than "not found";
        // saving the run will report that error.
        make()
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
        conditions: &Conditions<'_>,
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

        if let Some(outcome) = self.reverify(guard, conditions, path, item) {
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
    fn reverify(
        &self,
        guard: &Guard,
        conditions: &Conditions<'_>,
        path: &Path,
        item: &Item,
    ) -> Option<RunOutcome> {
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
        if let Some(p) = planned
            && !p.same_object(&meta.identity)
        {
            return skip(SkipReason::Changed);
        }
        // A project directory whose marker (the `Cargo.toml` beside a
        // `target`) is gone is no longer the project's build output.
        if let Some(rule) = self.rules().get(&item.rule)
            && rule.scope == Scope::Projects
            && !has_marker_on_disk(
                self.ports().fs.as_ref(),
                self.os().case_insensitive(),
                rule,
                path,
            )
        {
            return skip(SkipReason::Changed);
        }
        // A rule condition that no longer holds (the recorded folder is
        // back, or the launcher now points at this version) means the entry
        // is no longer what the rule targets.
        if let Some(rule) = self.rules().get(&item.rule)
            && conditions.check(rule, path).is_none()
        {
            return skip(SkipReason::Changed);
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

/// 32 bits that differ between calls and between processes: a per-process
/// counter mixed with std's randomly seeded hasher keys.
fn run_id_suffix() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(COUNTER.fetch_add(1, Ordering::Relaxed));
    h.finish() as u32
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
        Approval, ApprovedBy, Bytes, Item, ItemId, Os, Risk, RuleId, Timestamp,
    };

    const PATH: &str = "/home/u/.cache/go-build";

    /// An item as the scanner would report it for `rule`: category, risk and
    /// reason come from the rule.
    fn item(w: &FakeWorld, path: &str, rule: &str) -> Item {
        let identity = w.fs.symlink_metadata(Path::new(path)).unwrap().identity;
        let rule = RuleId::new(rule).unwrap();
        let def = w.engine.rules().get(&rule).unwrap();
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: def.category,
            risk: def.risk,
            rule: rule.clone(),
            bytes: Bytes {
                bytes_logical: 100,
                bytes_reclaimable: 4096,
                estimate: false,
            },
            reason_key: def.reason_key.clone(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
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
                item: item(&w, p, "app-cache.user-apps"),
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
    fn the_approval_method_reaches_the_run_and_the_audit_log() {
        let (w, plan) = setup(&["/home/u/.cache/go-build"]);
        struct Confirming;
        impl crate::ports::Approver for Confirming {
            fn request(
                &self,
                plan: &Plan,
                now: Timestamp,
            ) -> crate::ports::PortResult<crate::ports::ApprovalDecision> {
                Ok(crate::ports::ApprovalDecision::Approved(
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
        let approval = w.engine.approve_plan(&plan, &Confirming).unwrap();
        assert_eq!(approval.method, Some(ApprovalMethod::GuiConfirm));
        assert_eq!(approval.by, ApprovedBy::Gui);

        let report = w.engine.apply_plan(&plan).unwrap();
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.approved_by, Some(ApprovedBy::Gui));
        assert_eq!(run.approval_method, Some(ApprovalMethod::GuiConfirm));
        assert!(!run.auto);
        assert!(w.audit.records().iter().any(|r| r.event
            == AuditEvent::PlanApproved {
                plan_hash: plan.plan_hash.clone(),
                by: ApprovedBy::Gui,
                policy_hash: None,
                method: Some(ApprovalMethod::GuiConfirm),
            }));
        let summary = &w.engine.list_runs().unwrap()[0];
        assert_eq!(summary.approval_method, Some(ApprovalMethod::GuiConfirm));

        // A typed-code approval carries no method.
        let (w, plan) = setup(&["/home/u/.cache/go-build"]);
        approve(&w, &plan);
        let report = w.engine.apply_plan(&plan).unwrap();
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.approval_method, None);
    }

    #[test]
    fn unapproved_plan_is_pending_and_touches_nothing() {
        let (w, plan) = setup(&[PATH]);
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(matches!(err, EngineError::PendingApproval { .. }));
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
        assert!(matches!(err, EngineError::PendingApproval { .. }));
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
        // A name on the protected list, inside a directory the rule targets.
        w.fs.add_file("/home/u/.cache/.env", 1);
        let mut extra = |p: &str| {
            plan.items.push(PlanItem {
                item: Item {
                    identity: None,
                    ..item(&w, "/home/u/.cache/a", "app-cache.user-apps")
                },
                action: PlanAction::Trash,
            });
            plan.items.last_mut().unwrap().item.path = p.to_owned();
        };
        extra("/home/u/.cache/c");
        extra("/home/u/.cache/gone");
        extra("/home/u/.cache/.env");
        let plan = Plan::new(Os::Linux, plan.created_at, plan.items);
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

    /// A user exclusion keeps an item out of the scan, out of a new plan, and
    /// stops an approved plan that already holds it (made before the
    /// exclusion, or by hand) at apply time.
    #[test]
    fn user_exclusions_hold_at_scan_plan_and_apply() {
        use crate::usecases::scan::ScanRequest;
        use kitx9_sweep_core::UserSettings;

        let (w, plan) = setup(&[PATH, "/home/u/.cache/other"]);
        // Planned and approved before the exclusion exists.
        approve(&w, &plan);
        let before = w.engine.scan(&ScanRequest::default()).unwrap();
        assert!(before.iter().any(|i| i.path == PATH));
        w.engine
            .set_settings(UserSettings {
                exclusions: vec![PATH.into()],
                ..UserSettings::default()
            })
            .unwrap();

        let scanned = w.engine.scan(&ScanRequest::default()).unwrap();
        assert!(
            scanned.iter().all(|i| i.path != PATH),
            "excluded path was scanned: {scanned:?}"
        );
        // A new plan refuses it.
        let excl = w
            .engine
            .selection_exclusions(&[plan.items[0].item.clone()])
            .unwrap();
        assert!(excl[0].is_some(), "excluded item is plannable");
        let planned = w
            .engine
            .plan_from(
                &[plan.items[0].item.clone()],
                &crate::usecases::plan::PlanRequest::selection(),
            )
            .unwrap();
        assert!(planned.plan.items.is_empty(), "{:?}", planned.plan);

        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.status, RunStatus::Partial);
        assert_eq!(
            report.skipped.len(),
            1,
            "only the excluded item is skipped: {:?}",
            report.skipped
        );
        assert_eq!(report.skipped[0].path, PATH);
        assert_eq!(
            report.skipped[0].outcome,
            RunOutcome::Skipped {
                reason: SkipReason::Protected
            }
        );
        assert!(w.fs.exists(PATH), "excluded path was touched");
        assert!(!w.fs.exists("/home/u/.cache/other"));

        // An exclusion inside a planned folder protects the whole folder.
        let (w, plan) = setup(&["/home/u/.cache/a"]);
        w.fs.add_file("/home/u/.cache/a/keep/x", 1);
        approve(&w, &plan);
        w.engine
            .set_settings(UserSettings {
                exclusions: vec!["/home/u/.cache/a/keep".into()],
                ..UserSettings::default()
            })
            .unwrap();
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.skipped.len(), 1);
        assert!(w.trash.tickets().is_empty());
        assert!(w.fs.exists("/home/u/.cache/a/keep/x"));
    }

    #[test]
    fn unreadable_settings_stop_apply_before_anything_is_touched() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.state.set_settings_unreadable();
        assert!(w.engine.apply_plan(&plan).is_err());
        assert!(w.fs.exists(PATH));
        assert!(w.trash.tickets().is_empty());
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
        let (w, plan) = setup(&["/home/u/.cache/a"]);
        approve(&w, &plan);
        w.fs.add_file("/home/u/.cache/a/deep/.env", 1);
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

    /// Nothing at all happened: no trash move, no command, no audit record,
    /// no run.
    fn assert_untouched(w: &FakeWorld) {
        assert!(w.trash.tickets().is_empty());
        assert!(w.tools.calls().is_empty());
        assert!(w.audit.records().is_empty());
        assert!(w.state.list_runs().unwrap().is_empty());
    }

    #[test]
    fn native_only_paths_are_never_moved() {
        let path = "/home/u/.local/share/docker";
        let w = FakeWorld::new();
        w.fs.add_file(format!("{path}/f"), 10);
        let rule = RuleId::new("containers.docker-system").unwrap();
        let native = w.engine.rules().get(&rule).unwrap().native.clone().unwrap();
        assert!(native.native_only);
        let mut it = item(&w, path, rule.as_str());
        it.identity = None;

        // A plan file that asks to trash a native_only path is refused whole.
        let forged = Plan::new(
            Os::Linux,
            w.clock.now(),
            vec![PlanItem {
                item: it.clone(),
                action: PlanAction::Trash,
            }],
        );
        approve(&w, &forged);
        let err = w.engine.apply_plan(&forged).unwrap_err();
        assert!(matches!(err, EngineError::InvalidPlan(_)), "{err:?}");
        assert_untouched(&w);
        assert!(w.fs.exists(path));

        // The rule's own command runs and moves nothing.
        let plan = Plan::new(
            Os::Linux,
            w.clock.now(),
            vec![PlanItem {
                item: it,
                action: PlanAction::NativeCommand {
                    program: native.program.clone(),
                    args: native.args.clone(),
                },
            }],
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
    }

    #[test]
    fn forged_native_commands_are_refused_before_anything_runs() {
        let path = "/home/u/.cache/go-build";
        let w = FakeWorld::new();
        w.fs.add_file(format!("{path}/f"), 10);
        let it = item(&w, path, "go.build-cache");
        let forged_actions = [
            // Another program.
            PlanAction::NativeCommand {
                program: "rm".into(),
                args: vec!["-rf".into(), "/home/u".into()],
            },
            // The right program, other arguments.
            PlanAction::NativeCommand {
                program: "go".into(),
                args: vec!["clean".into(), "-modcache".into()],
            },
            // A trash move for a rule that has a native command.
            PlanAction::Trash,
        ];
        for action in forged_actions {
            let plan = Plan::new(
                Os::Linux,
                w.clock.now(),
                vec![PlanItem {
                    item: it.clone(),
                    action: action.clone(),
                }],
            );
            approve(&w, &plan);
            let err = w.engine.apply_plan(&plan).unwrap_err();
            assert!(matches!(err, EngineError::InvalidPlan(_)), "{action:?}");
            assert_untouched(&w);
        }
    }

    #[test]
    fn unknown_rules_and_forged_totals_are_refused() {
        let (w, plan) = setup(&[PATH]);

        let mut unknown = plan.items.clone();
        unknown[0].item.rule = RuleId::new("made.up").unwrap();
        let unknown = Plan::new(Os::Linux, w.clock.now(), unknown);
        approve(&w, &unknown);
        let err = w.engine.apply_plan(&unknown).unwrap_err();
        assert!(matches!(err, EngineError::InvalidPlan(ref d) if d.contains("unknown rule")));

        // A writer that lowers the totals and recomputes the hash.
        let mut low = plan.clone();
        low.totals.bytes.bytes_reclaimable = 1;
        low.plan_hash = low.compute_hash();
        approve(&w, &low);
        let err = w.engine.apply_plan(&low).unwrap_err();
        assert!(matches!(err, EngineError::InvalidPlan(ref d) if d.contains("totals")));

        let mut schema = plan.clone();
        schema.schema = "kitx9-sweep/plan@9".into();
        schema.plan_hash = schema.compute_hash();
        approve(&w, &schema);
        let err = w.engine.apply_plan(&schema).unwrap_err();
        assert!(matches!(err, EngineError::InvalidPlan(ref d) if d.contains("schema")));
        assert_untouched(&w);
    }

    #[test]
    fn approval_is_used_up_by_apply_even_after_undo() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert!(!w.fs.exists(PATH));

        // Undo puts it back; the approval is still within its lifetime.
        w.engine.undo(&report.run_id).unwrap();
        assert!(w.fs.exists(PATH));
        assert!(w.engine.require_approval(&plan, w.clock.now()).is_ok());

        let trashed = w.trash.tickets().len();
        let audit = w.audit.records().len();
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(
            matches!(&err, EngineError::PlanAlreadyApplied(id) if id == &report.run_id),
            "{err:?}"
        );
        assert_eq!(err.code(), kitx9_sweep_core::ErrorCode::PlanAlreadyApplied);
        assert!(w.fs.exists(PATH), "nothing was trashed again");
        assert_eq!(w.trash.tickets().len(), trashed);
        assert_eq!(w.audit.records().len(), audit);
        assert_eq!(w.state.list_runs().unwrap().len(), 1);
        // Same by hash.
        w.state.save_plan(&plan).unwrap();
        assert!(matches!(
            w.engine.apply(&plan.plan_hash),
            Err(EngineError::PlanAlreadyApplied(_))
        ));
    }

    #[test]
    fn a_failed_run_that_touched_nothing_leaves_the_approval_usable() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        // A run that stopped before its first action.
        let mut run = Run::new(
            RunId("run-1-00000000".into()),
            plan.plan_hash.clone(),
            w.clock.now(),
        );
        run.status = RunStatus::Failed;
        w.state.save_run(&run).unwrap();
        assert_eq!(w.engine.applied_run(&plan.plan_hash).unwrap(), None);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.status, RunStatus::Completed);

        // A failed run that trashed something uses it up.
        let (w, plan) = setup(&["/home/u/.cache/a", "/home/u/.cache/b"]);
        approve(&w, &plan);
        w.trash.panic_on("/home/u/.cache/b");
        let engine = w.engine.clone();
        let crashed =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.apply_plan(&plan)));
        assert!(crashed.is_err());
        let id = w.state.list_runs().unwrap()[0].clone();
        assert_eq!(w.state.load_run(&id).unwrap().status, RunStatus::Failed);
        assert!(matches!(
            w.engine.apply_plan(&plan),
            Err(EngineError::PlanAlreadyApplied(ref r)) if r == &id
        ));
    }

    #[test]
    fn apply_killed_midway_leaves_a_usable_run() {
        let paths = ["/home/u/.cache/a", "/home/u/.cache/b", "/home/u/.cache/c"];
        let (w, plan) = setup(&paths);
        approve(&w, &plan);
        // The process dies while moving the third item.
        w.trash.panic_on(paths[2]);
        let engine = w.engine.clone();
        let crashed =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.apply_plan(&plan)));
        assert!(crashed.is_err());

        let ids = w.state.list_runs().unwrap();
        assert_eq!(ids.len(), 1, "the run was saved before the crash");
        let run = w.state.load_run(&ids[0]).unwrap();
        assert_eq!(run.status, RunStatus::Failed);
        assert_eq!(run.finished_at, None);
        assert_eq!(run.entries.len(), 2);
        assert_eq!(run.pending_trash(), 2 * 4096);
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 2 * 4096);
        assert!(w.fs.exists(paths[2]));

        // Undo finds and restores what the killed apply trashed.
        let undo = w.engine.undo(&run.id).unwrap();
        assert_eq!(undo.restored_count, 2);
        assert!(paths.iter().all(|p| w.fs.exists(p)));
    }

    #[test]
    fn killed_apply_can_be_purged() {
        let paths = ["/home/u/.cache/a", "/home/u/.cache/b"];
        let (w, plan) = setup(&paths);
        approve(&w, &plan);
        w.trash.panic_on(paths[1]);
        let engine = w.engine.clone();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.apply_plan(&plan)));
        w.clock.advance_hours(80);
        let report = w
            .engine
            .purge(&crate::usecases::purge::PurgeRequest::default())
            .unwrap();
        assert_eq!(report.purged_items, 1);
        assert_eq!(w.trash.purged()[0].original_path, paths[0]);
    }

    #[test]
    fn run_is_saved_before_the_first_item() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.trash.panic_on(PATH);
        let engine = w.engine.clone();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| engine.apply_plan(&plan)));
        let ids = w.state.list_runs().unwrap();
        assert_eq!(ids.len(), 1);
        let run = w.state.load_run(&ids[0]).unwrap();
        assert_eq!(run.status, RunStatus::Failed);
        assert!(run.entries.is_empty());
    }

    #[test]
    fn trashed_entries_record_identity_at_the_trash_path() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        let report = w.engine.apply_plan(&plan).unwrap();
        let run = w.state.load_run(&report.run_id).unwrap();
        let RunOutcome::Trashed { ticket } = &run.entries[0].outcome else {
            panic!("{:?}", run.entries[0].outcome)
        };
        let at_trash =
            w.fs.symlink_metadata(Path::new(&ticket.trash_path))
                .unwrap()
                .identity;
        assert_eq!(ticket.identity, Some(at_trash));
        assert!(ticket.is_in_trash());
        assert_eq!(run.schema, "kitx9-sweep/run@5");
    }

    #[test]
    fn two_runs_in_the_same_millisecond_get_distinct_ids() {
        let (w, both) = setup(&["/home/u/.cache/a", "/home/u/.cache/b"]);
        let plans: Vec<Plan> = both
            .items
            .into_iter()
            .map(|i| Plan::new(Os::Linux, both.created_at, vec![i]))
            .collect();
        plans.iter().for_each(|p| approve(&w, p));
        // The clock does not move between the two applies.
        let first = w.engine.apply_plan(&plans[0]).unwrap();
        let second = w.engine.apply_plan(&plans[1]).unwrap();
        assert_ne!(first.run_id, second.run_id);
        let prefix = format!("run-{}-", w.clock.now().unix_ms());
        assert!(first.run_id.0.starts_with(&prefix), "{}", first.run_id);
        assert!(second.run_id.0.starts_with(&prefix), "{}", second.run_id);
        assert_eq!(w.state.list_runs().unwrap().len(), 2);

        let ids: std::collections::HashSet<_> = (0..1000)
            .map(|_| w.engine.new_run_id(w.clock.now()))
            .collect();
        assert_eq!(ids.len(), 1000);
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

    /// A hand-built plan holding a user_data folder with a protected `.env`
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

    #[test]
    fn an_unreadable_run_file_makes_apply_fail_closed() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        w.state.add_unreadable_run("run-bad");
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(
            matches!(&err, EngineError::RunUnreadable(f) if f == "run-bad"),
            "{err:?}"
        );
        assert_eq!(err.code().code(), "run_unreadable");
        assert!(w.fs.exists(PATH), "nothing was trashed");
        assert!(w.trash.tickets().is_empty());
        assert!(w.audit.records().is_empty());
        // The lock was released by the refusal.
        drop(w.state.lock_plan(&plan.plan_hash).unwrap());
    }

    #[test]
    fn a_held_plan_lock_refuses_apply_with_its_own_code() {
        let (w, plan) = setup(&[PATH]);
        approve(&w, &plan);
        let held = w.state.lock_plan(&plan.plan_hash).unwrap();
        let err = w.engine.apply_plan(&plan).unwrap_err();
        assert!(
            matches!(&err, EngineError::PlanApplyInProgress(h) if h == &plan.plan_hash),
            "{err:?}"
        );
        assert_eq!(err.code().code(), "plan_apply_in_progress");
        assert!(w.fs.exists(PATH));
        assert!(w.state.list_runs().unwrap().is_empty());
        drop(held);
        assert_eq!(
            w.engine.apply_plan(&plan).unwrap().status,
            RunStatus::Completed
        );
    }

    #[test]
    fn two_applies_of_one_plan_at_the_same_time_run_once() {
        for _ in 0..20 {
            let (w, plan) = setup(&[PATH]);
            approve(&w, &plan);
            let barrier = std::sync::Barrier::new(2);
            let results: Vec<_> = std::thread::scope(|s| {
                let handles: Vec<_> = (0..2)
                    .map(|_| {
                        s.spawn(|| {
                            barrier.wait();
                            w.engine.apply_plan(&plan)
                        })
                    })
                    .collect();
                handles.into_iter().map(|h| h.join().unwrap()).collect()
            });
            let ok = results.iter().filter(|r| r.is_ok()).count();
            assert_eq!(ok, 1, "{results:?}");
            for r in results.iter().filter_map(|r| r.as_ref().err()) {
                assert!(
                    matches!(
                        r,
                        EngineError::PlanApplyInProgress(_) | EngineError::PlanAlreadyApplied(_)
                    ),
                    "{r:?}"
                );
            }
            assert_eq!(w.state.list_runs().unwrap().len(), 1);
            assert_eq!(w.trash.tickets().len(), 1);
        }
    }

    // Forged plan files. An agent can write any plan file and hand it to
    // `agent apply --plan`; with a policy on, no human reads it. Every item
    // must be what its rule targets on this system, with the rule's
    // category, risk and reason, whoever approves the plan.

    const DOCS: &str = "/home/u/Documents";
    const PIP: &str = "/home/u/.cache/pip";

    /// A one-item plan of `item`, trashed.
    fn single(w: &FakeWorld, item: Item) -> Plan {
        Plan::new(
            Os::Linux,
            w.clock.now(),
            vec![PlanItem {
                item,
                action: PlanAction::Trash,
            }],
        )
    }

    /// Plans an agent could forge, each named, in a world with a pip cache
    /// and a documents folder.
    fn forgeries(w: &FakeWorld) -> Vec<(&'static str, Plan)> {
        w.fs.add_file(format!("{PIP}/a"), 10);
        w.fs.add_file(format!("{DOCS}/thesis.odt"), 10);
        let pip = item(w, PIP, "python.pip-cache");
        // The same directory again, through the wildcard rule.
        let again = item(w, PIP, "app-cache.user-apps");
        vec![
            // A cache rule pointed at a folder it never targets.
            ("path", single(w, item(w, DOCS, "node.npm-cache"))),
            (
                "path and risk",
                single(
                    w,
                    Item {
                        risk: Risk::Regenerable,
                        ..item(w, DOCS, "node.npm-cache")
                    },
                ),
            ),
            // The rule's own path with a milder risk.
            (
                "risk",
                single(
                    w,
                    Item {
                        risk: Risk::Regenerable,
                        ..pip.clone()
                    },
                ),
            ),
            (
                "category",
                single(
                    w,
                    Item {
                        category: kitx9_sweep_core::Category::Go,
                        ..pip.clone()
                    },
                ),
            ),
            (
                "reason",
                single(
                    w,
                    Item {
                        reason_key: "rule.app-cache.user-apps.reason".into(),
                        ..pip.clone()
                    },
                ),
            ),
            // A rule of another system.
            (
                "os",
                single(
                    w,
                    Item {
                        rule: RuleId::new("xcode.derived-data").unwrap(),
                        ..item(w, DOCS, "app-cache.user-apps")
                    },
                ),
            ),
            // Two items for one directory.
            (
                "overlap",
                Plan::new(
                    Os::Linux,
                    w.clock.now(),
                    vec![
                        PlanItem {
                            item: pip,
                            action: PlanAction::Trash,
                        },
                        PlanItem {
                            item: again,
                            action: PlanAction::Trash,
                        },
                    ],
                ),
            ),
        ]
    }

    fn assert_nothing_moved(w: &FakeWorld) {
        assert!(w.trash.tickets().is_empty());
        assert!(w.tools.calls().is_empty());
        assert!(w.state.list_runs().unwrap().is_empty());
        assert!(w.fs.exists(format!("{DOCS}/thesis.odt")));
        assert!(w.fs.exists(format!("{PIP}/a")));
    }

    #[test]
    fn forged_items_are_refused_on_approve_and_on_apply_with_a_human_approval() {
        let w = FakeWorld::new();
        for (name, plan) in forgeries(&w) {
            let err = w
                .engine
                .approve_plan(
                    &plan,
                    &crate::testing::FakeApprover::approving(ApprovedBy::Tty),
                )
                .unwrap_err();
            assert!(
                matches!(err, EngineError::InvalidPlan(_)),
                "{name}: {err:?}"
            );
            // Even with an approval record in place (written by hand).
            approve(&w, &plan);
            let err = w.engine.apply_plan(&plan).unwrap_err();
            assert!(
                matches!(err, EngineError::InvalidPlan(_)),
                "{name}: {err:?}"
            );
            assert_nothing_moved(&w);
        }
        assert!(w.audit.records().is_empty());
    }

    fn policy_on_with_everything_allowed(w: &FakeWorld) {
        w.engine
            .set_policy(
                &kitx9_sweep_core::PolicySettings {
                    enabled: true,
                    allow_user_data: true,
                    allow_native_commands: true,
                    ..Default::default()
                },
                kitx9_sweep_core::HumanSurface::Tty,
                &crate::testing::FakeApprover::approving(ApprovedBy::Tty),
            )
            .unwrap();
    }

    #[test]
    fn forged_items_are_refused_under_the_policy() {
        let w = FakeWorld::new();
        policy_on_with_everything_allowed(&w);
        let audited = w.audit.records().len();
        for (name, plan) in forgeries(&w) {
            assert!(
                w.engine.policy_coverage(&plan).is_err(),
                "{name}: the policy must not cover it"
            );
            let err = w.engine.apply_plan(&plan).unwrap_err();
            assert!(
                matches!(err, EngineError::InvalidPlan(_)),
                "{name}: {err:?}"
            );
            assert_nothing_moved(&w);
        }
        // No automatic approval was recorded.
        assert_eq!(w.audit.records().len(), audited);
    }

    /// Plans that pass the rules check but are not what the rule finds on
    /// disk now: the policy does not cover them (`item_not_from_rule`), so
    /// apply waits for a human and nothing moves.
    #[test]
    fn under_the_policy_items_are_derived_again_from_disk() {
        use kitx9_sweep_core::PolicyGap;
        let pending = |w: &FakeWorld, plan: &Plan| {
            let err = w.engine.apply_plan(plan).unwrap_err();
            match err {
                EngineError::PendingApproval { policy_gaps, .. } => policy_gaps,
                other => panic!("{other:?}"),
            }
        };
        let fresh = |w: &FakeWorld| {
            w.fs.add_file(format!("{PIP}/a"), 10);
            w.engine
                .plan(&crate::usecases::plan::PlanRequest::default())
                .unwrap()
                .plan
        };
        let reshape = |plan: &Plan, f: &dyn Fn(&mut Item)| {
            let mut items = plan.items.clone();
            f(&mut items[0].item);
            Plan::new(plan.os, plan.created_at, items)
        };

        // The real plan runs.
        let w = FakeWorld::new();
        policy_on_with_everything_allowed(&w);
        let plan = fresh(&w);
        assert_eq!(plan.items.len(), 1);
        assert!(w.engine.policy_coverage(&plan).is_ok());

        let cases: Vec<(&str, Plan)> = vec![
            // Smaller than it is, to slip under a size limit.
            (
                "bytes",
                reshape(&plan, &|i| {
                    i.bytes.bytes_logical = 1;
                    i.bytes.bytes_reclaimable = 1;
                }),
            ),
            // Another object than the one planned.
            (
                "identity",
                reshape(&plan, &|i| {
                    if let Some(id) = i.identity.as_mut() {
                        id.inode += 1;
                    }
                }),
            ),
            ("no identity", reshape(&plan, &|i| i.identity = None)),
        ];
        for (name, forged) in cases {
            assert_eq!(
                pending(&w, &forged),
                vec![PolicyGap::ItemNotFromRule],
                "{name}"
            );
            assert!(w.trash.tickets().is_empty(), "{name}");
            assert!(w.state.list_runs().unwrap().is_empty(), "{name}");
        }

        // The disk changed after planning: the item grew.
        w.fs.add_file(format!("{PIP}/b"), 1_000_000);
        assert_eq!(pending(&w, &plan), vec![PolicyGap::ItemNotFromRule]);
        assert!(w.trash.tickets().is_empty());
        assert!(w.state.list_runs().unwrap().is_empty());

        // A held file appeared inside it.
        let w = FakeWorld::new();
        policy_on_with_everything_allowed(&w);
        let plan = fresh(&w);
        w.process.hold(format!("{PIP}/a"), 7, "pip");
        assert_eq!(pending(&w, &plan), vec![PolicyGap::ItemNotFromRule]);
        assert!(w.trash.tickets().is_empty());
    }

    mod agent_credentials {
        //! AI agent and developer credentials are never scan candidates and
        //! are refused at apply, even when a rule reaches them.

        use super::*;
        use crate::usecases::plan::PlanRequest;
        use crate::usecases::scan::ScanRequest;
        use kitx9_sweep_rules::RuleSet;

        /// A Linux world with one extra rule that lists every entry of the
        /// home directory and of the agent folders, so a rule reaches them.
        fn home_catch_all() -> FakeWorld {
            let rules = RuleSet::from_sources([(
                "t.toml",
                r#"
[[rule]]
id = "test.home-all"
category = "other"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
[rule.paths]
linux = ["{home}/*", "{home}/.claude/*", "{home}/.codex/*"]
"#,
            )])
            .unwrap();
            let w = FakeWorld::with(FakeWorld::new().engine.vars().clone(), rules);
            for f in [
                "/home/u/.claude/.credentials.json",
                "/home/u/.claude/projects/p/s.jsonl",
                "/home/u/.claude.json",
                "/home/u/.claude.json.backup",
                "/home/u/.codex/auth.json",
                "/home/u/.codex/sessions/s.jsonl",
                "/home/u/scratch/f",
            ] {
                w.fs.add_file(f, 10);
            }
            w
        }

        fn scan_paths(w: &FakeWorld) -> Vec<String> {
            w.engine
                .scan(&ScanRequest::default())
                .unwrap()
                .into_iter()
                .map(|i| i.path)
                .collect()
        }

        fn skip_reasons(report: &ApplyReport) -> Vec<SkipReason> {
            report
                .skipped
                .iter()
                .map(|e| match &e.outcome {
                    RunOutcome::Skipped { reason } => reason.clone(),
                    o => panic!("{o:?}"),
                })
                .collect()
        }

        fn plan_of(w: &FakeWorld, paths: &[&str], rule: &str) -> Plan {
            let items = paths
                .iter()
                .map(|p| PlanItem {
                    item: item(w, p, rule),
                    action: PlanAction::Trash,
                })
                .collect();
            Plan::new(Os::Linux, w.clock.now(), items)
        }

        #[test]
        fn agent_folders_are_never_scan_candidates() {
            let w = home_catch_all();
            let found = scan_paths(&w);
            assert!(found.contains(&"/home/u/scratch".to_owned()), "{found:?}");
            for p in &found {
                assert!(
                    !p.starts_with("/home/u/.claude") && !p.starts_with("/home/u/.codex"),
                    "{p} became a candidate"
                );
            }
        }

        #[test]
        fn agent_folders_are_rejected_at_apply() {
            let w = home_catch_all();
            let plan = plan_of(
                &w,
                &[
                    "/home/u/.claude",
                    "/home/u/.claude.json",
                    "/home/u/.codex/sessions",
                    "/home/u/scratch",
                ],
                "test.home-all",
            );
            approve(&w, &plan);
            let report = w.engine.apply_plan(&plan).unwrap();
            assert_eq!(
                skip_reasons(&report),
                [
                    SkipReason::Protected,
                    SkipReason::Protected,
                    SkipReason::Protected
                ]
            );
            // Only the unprotected folder moved.
            assert_eq!(w.trash.tickets().len(), 1);
            for f in [
                "/home/u/.claude/.credentials.json",
                "/home/u/.claude.json",
                "/home/u/.codex/auth.json",
                "/home/u/.codex/sessions/s.jsonl",
            ] {
                assert!(w.fs.exists(f), "{f}");
            }
            assert!(!w.fs.exists("/home/u/scratch/f"));
        }

        /// The embedded `{cache}/*` catch-all with a key file in one entry.
        fn cache_with_key() -> FakeWorld {
            let w = FakeWorld::new();
            for f in [
                "/home/u/.cache/tool/blob",
                "/home/u/.cache/tool/sub/server.pem",
                "/home/u/.cache/id_ed25519",
                "/home/u/.cache/huggingface/token",
                "/home/u/.cache/huggingface/hub/model.bin",
                "/home/u/.cache/other/f",
            ] {
                w.fs.add_file(f, 10);
            }
            w
        }

        #[test]
        fn key_file_in_a_cache_dir_is_never_a_candidate_or_planned() {
            let w = cache_with_key();
            let items = w.engine.scan(&ScanRequest::default()).unwrap();
            let by_path = |p: &str| items.iter().find(|i| i.path == p);
            for p in [
                "/home/u/.cache/tool/sub/server.pem",
                "/home/u/.cache/id_ed25519",
                // Holds a token: the guard drops this catch-all entry.
                "/home/u/.cache/huggingface",
                "/home/u/.cache/huggingface/token",
            ] {
                assert!(by_path(p).is_none(), "{p} became a candidate");
            }
            let tool = by_path("/home/u/.cache/tool").unwrap();
            assert!(tool.contains_protected);
            assert!(!tool.selected);
            assert!(by_path("/home/u/.cache/other").unwrap().selected);

            let out = w
                .engine
                .plan_from(&items, &PlanRequest::selection())
                .unwrap();
            let planned: Vec<_> = out.plan.items.iter().map(|i| &i.item.path).collect();
            assert_eq!(planned, ["/home/u/.cache/other"]);
        }

        #[test]
        fn key_file_in_a_cache_dir_is_rejected_at_apply() {
            let w = cache_with_key();
            let plan = plan_of(
                &w,
                &[
                    "/home/u/.cache/tool",
                    "/home/u/.cache/id_ed25519",
                    "/home/u/.cache/other",
                ],
                "app-cache.user-apps",
            );
            approve(&w, &plan);
            let report = w.engine.apply_plan(&plan).unwrap();
            assert_eq!(
                skip_reasons(&report),
                [SkipReason::Protected, SkipReason::Protected]
            );
            assert_eq!(w.trash.tickets().len(), 1);
            assert!(w.fs.exists("/home/u/.cache/tool/sub/server.pem"));
            assert!(w.fs.exists("/home/u/.cache/id_ed25519"));
        }

        #[test]
        fn test_keys_in_dependency_stores_keep_them_cleanable() {
            let w = FakeWorld::new();
            let src = "/home/u/.cargo/registry/src";
            w.fs.add_file(format!("{src}/index/rsa-0.9.10/tests/key.pem"), 10);
            w.fs.add_file(format!("{src}/index/ssh-0.1/testdata/id_rsa"), 10);
            let items = w.engine.scan(&ScanRequest::default()).unwrap();
            let reg = items.iter().find(|i| i.path == src).unwrap();
            assert!(!reg.contains_protected);
            assert!(reg.selected);
        }
    }
}
