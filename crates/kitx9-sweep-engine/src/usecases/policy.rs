//! `policy`: the auto-approve policy (ADR 0010).
//!
//! A human turns auto-approve on once; after that `apply` runs a plan that
//! has no approval of its own when the stored policy covers it (see
//! [`Engine::policy_coverage`]), and records `approved_by: policy` with the
//! policy hash on the run and in the audit log.
//!
//! The rules for changing it:
//!
//! * Turning it on or widening it (see [`Policy::widens`]) goes through an
//!   [`Approver`], like a plan approval: the human types the first four hex
//!   characters of the new document's hash. Only [`Engine::set_policy`] and
//!   [`Engine::set_policy_with_attempts`] do this, and both need an
//!   `Approver`, which agent surfaces never construct.
//! * Turning it off or narrowing it needs no code
//!   ([`Engine::narrow_policy`], [`Engine::turn_off_policy`]); any human
//!   surface may do it.
//! * Reading it is free: [`Engine::policy_status`].
//!
//! Every change writes its audit record before `policy.json` is replaced.

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::output::PolicyStateView;
use kitx9_sweep_core::{
    HumanSurface, Lang, Plan, Policy, PolicyGap, PolicyHash, PolicySettings, PolicyState, Timestamp,
};

use crate::ports::{Approver, PolicyDecision};
use crate::usecases::attempts::ApprovalAttempts;
use crate::{Engine, EngineError};

/// The [`ApprovalAttempts`] key that counts wrong policy codes. It cannot
/// collide with a plan hash (64 hex characters).
pub const POLICY_ATTEMPTS_KEY: &str = "policy";

/// The stored policy and its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyStatus {
    pub state: PolicyState,
    /// The stored document, when it can be read.
    pub policy: Option<Policy>,
}

impl PolicyStatus {
    pub fn hash(&self) -> Option<PolicyHash> {
        self.policy.as_ref().map(Policy::hash)
    }

    /// The JSON view `agent status`, `doctor` and `policy show` print.
    pub fn view(&self, lang: Lang) -> PolicyStateView {
        PolicyStateView::render(self.state, self.policy.as_ref(), lang)
    }
}

/// A change computed before it is made: the document that would be stored
/// and whether storing it widens the policy (and so needs the code).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PolicyProposal {
    pub policy: Policy,
    /// The stored policy it replaces, when one can be read.
    pub current: Option<Policy>,
    pub widens: bool,
}

impl Engine {
    /// The stored policy and its state now. A `policy.json` that cannot be
    /// read is [`PolicyState::Invalid`] and covers nothing.
    pub fn policy_status(&self) -> PolicyStatus {
        self.policy_status_at(self.ports().clock.now())
    }

    fn policy_status_at(&self, now: Timestamp) -> PolicyStatus {
        match self.ports().state.load_policy() {
            Ok(Some(p)) => PolicyStatus {
                state: p.state(now),
                policy: Some(p),
            },
            Ok(None) => PolicyStatus {
                state: PolicyState::Off,
                policy: None,
            },
            Err(_) => PolicyStatus {
                state: PolicyState::Invalid,
                policy: None,
            },
        }
    }

    /// Whether the stored policy covers `plan` now: `Ok` with the policy
    /// hash, or every reason it does not. When the risk, action and size
    /// checks pass, every item is also re-derived from a fresh look at the
    /// file system through its rule, ignoring the plan's own values; any
    /// difference is [`PolicyGap::ItemNotFromRule`] (and so is a failure to
    /// look). `apply` still re-verifies every item right before acting and
    /// refuses used-up plans first.
    pub fn policy_coverage(&self, plan: &Plan) -> Result<PolicyHash, Vec<PolicyGap>> {
        self.policy_coverage_at(plan, self.ports().clock.now())
    }

    pub(crate) fn policy_coverage_at(
        &self,
        plan: &Plan,
        now: Timestamp,
    ) -> Result<PolicyHash, Vec<PolicyGap>> {
        let status = self.policy_status_at(now);
        let Some(policy) = status.policy else {
            return Err(vec![match status.state {
                PolicyState::Invalid => PolicyGap::PolicyInvalid,
                _ => PolicyGap::PolicyOff,
            }]);
        };
        let gaps = policy.gaps(plan, now);
        if !gaps.is_empty() {
            return Err(gaps);
        }
        let items: Vec<&kitx9_sweep_core::Item> = plan.items.iter().map(|p| &p.item).collect();
        match self.items_not_from_rules(&items) {
            Ok(differ) if differ.is_empty() => Ok(policy.hash()),
            _ => Err(vec![PolicyGap::ItemNotFromRule]),
        }
    }

    /// The document `settings` would become if `by` wrote it now, and
    /// whether that widens the stored policy. Refuses an enabled policy
    /// whose expiry is not in the future.
    pub fn propose_policy(
        &self,
        settings: &PolicySettings,
        by: HumanSurface,
    ) -> Result<PolicyProposal, EngineError> {
        let now = self.ports().clock.now();
        if settings.enabled
            && let Some(at) = settings.expires_at
            && at <= now
        {
            return Err(EngineError::InvalidPolicy(
                "the expiry must be in the future".into(),
            ));
        }
        let current = self.policy_status_at(now).policy;
        let policy = Policy::new(settings, now, by);
        let widens = policy.widens(current.as_ref(), now);
        Ok(PolicyProposal {
            policy,
            current,
            widens,
        })
    }

    /// Turns the policy off or narrows it, without a code. Refuses with
    /// [`EngineError::PolicyNeedsApproval`] a change that would widen it.
    pub fn narrow_policy(
        &self,
        settings: &PolicySettings,
        by: HumanSurface,
    ) -> Result<Policy, EngineError> {
        let proposal = self.propose_policy(settings, by)?;
        if proposal.widens {
            return Err(EngineError::PolicyNeedsApproval);
        }
        self.store_policy(proposal.policy, by, false)
    }

    /// Turns auto-approve off, keeping the other settings for display.
    pub fn turn_off_policy(&self, by: HumanSurface) -> Result<Policy, EngineError> {
        let mut settings = self
            .policy_status()
            .policy
            .map(|p| p.settings())
            .unwrap_or_default();
        settings.enabled = false;
        self.narrow_policy(&settings, by)
    }

    /// Stores `settings`. A change that turns auto-approve on or widens it
    /// is shown to `approver`, and stored only when the human typed the
    /// code of exactly that document; any other change is stored without
    /// asking. A wrong code is [`EngineError::ApprovalDenied`].
    pub fn set_policy(
        &self,
        settings: &PolicySettings,
        by: HumanSurface,
        approver: &dyn Approver,
    ) -> Result<Policy, EngineError> {
        let proposal = self.propose_policy(settings, by)?;
        if !proposal.widens {
            return self.store_policy(proposal.policy, by, false);
        }
        let now = self.ports().clock.now();
        let hash = proposal.policy.hash();
        match approver.request_policy(&proposal.policy, proposal.current.as_ref(), now)? {
            // Never trust the approver blindly: the code must be for this
            // exact document.
            PolicyDecision::Approved(h) if h == hash => {}
            _ => return Err(EngineError::ApprovalDenied),
        }
        self.store_policy(proposal.policy, by, true)
    }

    /// [`Engine::set_policy`] under the wrong-code limit, counted under
    /// [`POLICY_ATTEMPTS_KEY`]: after three wrong codes every widening is
    /// refused with [`EngineError::ApprovalLocked`] until the surface
    /// restarts. Narrowing is never locked.
    pub fn set_policy_with_attempts(
        &self,
        attempts: &ApprovalAttempts,
        settings: &PolicySettings,
        by: HumanSurface,
        approver: &dyn Approver,
    ) -> Result<Policy, EngineError> {
        if !self.propose_policy(settings, by)?.widens {
            return self.narrow_policy(settings, by);
        }
        attempts.attempt(POLICY_ATTEMPTS_KEY, || {
            self.set_policy(settings, by, approver)
        })
    }

    /// Writes the audit record, then `policy.json`.
    fn store_policy(
        &self,
        policy: Policy,
        by: HumanSurface,
        approved: bool,
    ) -> Result<Policy, EngineError> {
        let policy_hash = policy.hash();
        let event = if approved {
            AuditEvent::PolicyApproved { policy_hash, by }
        } else {
            AuditEvent::PolicyNarrowed {
                policy_hash,
                by,
                enabled: policy.enabled,
            }
        };
        self.ports()
            .audit
            .append(&AuditRecord {
                at: self.ports().clock.now(),
                event,
            })
            .map_err(|e| EngineError::AuditUnavailable(e.to_string()))?;
        self.ports().state.save_policy(&policy)?;
        Ok(policy)
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::audit::AuditEvent;
    use kitx9_sweep_core::{ApprovedBy, Plan, PlanAction, Risk};

    use super::*;
    use crate::ports::{PortResult, StateStore};
    use crate::testing::{FAKE_EPOCH, FakeApprover, FakeWorld};
    use crate::usecases::attempts::MAX_WRONG_CODES;
    use crate::usecases::plan::PlanRequest;

    fn on() -> PolicySettings {
        PolicySettings {
            enabled: true,
            ..PolicySettings::default()
        }
    }

    fn turn_on(w: &FakeWorld, settings: PolicySettings) -> Policy {
        w.engine
            .set_policy(
                &settings,
                HumanSurface::Tty,
                &FakeApprover::approving(ApprovedBy::Tty),
            )
            .unwrap()
    }

    /// A stored plan of one pip cache (re-download, trash) of 10 bytes.
    fn saved_plan(w: &FakeWorld) -> Plan {
        w.fs.add_dir("/home/u/.cache/pip");
        w.fs.add_file("/home/u/.cache/pip/a", 10);
        let out = w.engine.plan(&PlanRequest::default()).unwrap();
        assert!(out.saved);
        out.plan
    }

    /// A stored plan of the one item `rule` finds after `setup`, planned
    /// with every risk allowed.
    fn real_plan(w: &FakeWorld, file: &str) -> Plan {
        w.fs.add_file(file, 10);
        let out = w.engine.plan(&PlanRequest::selection()).unwrap();
        assert!(out.saved);
        assert_eq!(out.plan.items.len(), 1, "{:?}", out.plan.items);
        out.plan
    }

    fn events(w: &FakeWorld) -> Vec<AuditEvent> {
        w.audit.records().into_iter().map(|r| r.event).collect()
    }

    fn gaps(w: &FakeWorld, plan: &Plan) -> Vec<PolicyGap> {
        w.engine.policy_coverage(plan).unwrap_err()
    }

    #[test]
    fn off_by_default_and_apply_waits_with_policy_off() {
        let w = FakeWorld::new();
        assert_eq!(w.engine.policy_status().state, PolicyState::Off);
        let plan = saved_plan(&w);
        let err = w.engine.apply(&plan.plan_hash).unwrap_err();
        let EngineError::PendingApproval { policy_gaps, .. } = &err else {
            panic!("{err:?}");
        };
        assert_eq!(policy_gaps, &[PolicyGap::PolicyOff]);
        assert_eq!(err.exit_code().code(), 75);
        let doc = err.pending(Lang::Vi).unwrap();
        assert_eq!(doc.schema, "kitx9-sweep/pending@1");
        assert_eq!(doc.policy_gaps[0].code, PolicyGap::PolicyOff);
        assert!(w.engine.list_runs().unwrap().is_empty());
    }

    #[test]
    fn widening_needs_the_code_of_the_exact_document() {
        let w = FakeWorld::new();
        // Denied: nothing stored, nothing audited.
        let err = w
            .engine
            .set_policy(&on(), HumanSurface::Tty, &FakeApprover::denying())
            .unwrap_err();
        assert!(matches!(err, EngineError::ApprovalDenied), "{err:?}");
        assert_eq!(w.state.load_policy().unwrap(), None);
        assert!(events(&w).is_empty());

        // An approver that answers for another document is not trusted.
        struct Other;
        impl Approver for Other {
            fn request(
                &self,
                _: &Plan,
                _: Timestamp,
            ) -> PortResult<crate::ports::ApprovalDecision> {
                Ok(crate::ports::ApprovalDecision::Denied)
            }
            fn request_policy(
                &self,
                _: &Policy,
                _: Option<&Policy>,
                _: Timestamp,
            ) -> PortResult<PolicyDecision> {
                Ok(PolicyDecision::Approved(PolicyHash("0".repeat(64))))
            }
        }
        let err = w
            .engine
            .set_policy(&on(), HumanSurface::Tty, &Other)
            .unwrap_err();
        assert!(matches!(err, EngineError::ApprovalDenied), "{err:?}");
        assert_eq!(w.state.load_policy().unwrap(), None);

        // An approver that does not offer policy approval refuses.
        struct PlansOnly;
        impl Approver for PlansOnly {
            fn request(
                &self,
                _: &Plan,
                _: Timestamp,
            ) -> PortResult<crate::ports::ApprovalDecision> {
                Ok(crate::ports::ApprovalDecision::Denied)
            }
        }
        assert!(
            w.engine
                .set_policy(&on(), HumanSurface::Tui, &PlansOnly)
                .is_err()
        );

        // Narrowing cannot be used to widen.
        let err = w
            .engine
            .narrow_policy(&on(), HumanSurface::Gui)
            .unwrap_err();
        assert!(matches!(err, EngineError::PolicyNeedsApproval), "{err:?}");
        assert_eq!(err.code().code(), "policy_needs_approval");

        let approver = FakeApprover::approving(ApprovedBy::Tty);
        let p = w
            .engine
            .set_policy(&on(), HumanSurface::Tty, &approver)
            .unwrap();
        assert_eq!(approver.requests(), 1);
        assert_eq!(p.approved_by, HumanSurface::Tty);
        assert_eq!(p.created_at, FAKE_EPOCH);
        assert_eq!(w.state.load_policy().unwrap(), Some(p.clone()));
        assert_eq!(w.engine.policy_status().state, PolicyState::On);
        assert_eq!(
            events(&w),
            vec![AuditEvent::PolicyApproved {
                policy_hash: p.hash(),
                by: HumanSurface::Tty
            }]
        );

        // Each guard rail loosened is a widening again.
        for s in [
            PolicySettings {
                allow_user_data: true,
                ..on()
            },
            PolicySettings {
                allow_native_commands: true,
                ..on()
            },
        ] {
            let err = w.engine.narrow_policy(&s, HumanSurface::Tty).unwrap_err();
            assert!(matches!(err, EngineError::PolicyNeedsApproval));
        }
    }

    #[test]
    fn narrowing_and_turning_off_need_no_code() {
        let w = FakeWorld::new();
        turn_on(
            &w,
            PolicySettings {
                allow_user_data: true,
                max_bytes: Some(1000),
                ..on()
            },
        );
        // A denying approver is never asked for a narrowing.
        let denying = FakeApprover::denying();
        let p = w
            .engine
            .set_policy(
                &PolicySettings {
                    max_bytes: Some(500),
                    ..on()
                },
                HumanSurface::Gui,
                &denying,
            )
            .unwrap();
        assert_eq!(denying.requests(), 0);
        assert_eq!(p.max_bytes, Some(500));
        assert!(!p.allow_user_data);
        assert_eq!(p.approved_by, HumanSurface::Gui);

        let off = w.engine.turn_off_policy(HumanSurface::Tui).unwrap();
        assert!(!off.enabled);
        assert_eq!(off.max_bytes, Some(500), "other settings are kept");
        assert_eq!(w.engine.policy_status().state, PolicyState::Off);
        let last = events(&w).pop().unwrap();
        assert_eq!(
            last,
            AuditEvent::PolicyNarrowed {
                policy_hash: off.hash(),
                by: HumanSurface::Tui,
                enabled: false
            }
        );
        // Turning on again is a widening.
        let err = w
            .engine
            .narrow_policy(&on(), HumanSurface::Tty)
            .unwrap_err();
        assert!(matches!(err, EngineError::PolicyNeedsApproval));
    }

    #[test]
    fn an_expiry_in_the_past_is_invalid() {
        let w = FakeWorld::new();
        let err = w
            .engine
            .set_policy(
                &PolicySettings {
                    expires_at: Some(FAKE_EPOCH),
                    ..on()
                },
                HumanSurface::Tty,
                &FakeApprover::approving(ApprovedBy::Tty),
            )
            .unwrap_err();
        assert!(matches!(err, EngineError::InvalidPolicy(_)), "{err:?}");
        assert_eq!(err.code().code(), "invalid_policy");
    }

    #[test]
    fn wrong_codes_lock_widening_but_not_narrowing() {
        let w = FakeWorld::new();
        let attempts = ApprovalAttempts::default();
        let denying = FakeApprover::denying();
        for _ in 0..MAX_WRONG_CODES {
            let err = w
                .engine
                .set_policy_with_attempts(&attempts, &on(), HumanSurface::Tui, &denying)
                .unwrap_err();
            assert!(matches!(err, EngineError::ApprovalDenied), "{err:?}");
        }
        assert!(attempts.status(POLICY_ATTEMPTS_KEY).locked);
        let approver = FakeApprover::approving(ApprovedBy::Tui);
        let err = w
            .engine
            .set_policy_with_attempts(&attempts, &on(), HumanSurface::Tui, &approver)
            .unwrap_err();
        assert!(matches!(err, EngineError::ApprovalLocked), "{err:?}");
        assert_eq!(approver.requests(), 0);
        assert_eq!(w.state.load_policy().unwrap(), None);
        // Turning it off is always possible.
        let off = PolicySettings::default();
        w.engine
            .set_policy_with_attempts(&attempts, &off, HumanSurface::Tui, &approver)
            .unwrap();
        // Plan approvals keep their own counters.
        assert!(!attempts.status(&"a".repeat(64)).locked);
    }

    #[test]
    fn a_covered_plan_applies_as_policy_and_says_so() {
        let w = FakeWorld::new();
        let policy = turn_on(&w, on());
        let plan = saved_plan(&w);
        assert_eq!(w.engine.policy_coverage(&plan), Ok(policy.hash()));

        let report = w.engine.apply(&plan.plan_hash).unwrap();
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.schema, "kitx9-sweep/run@5");
        assert_eq!(run.approved_by, Some(ApprovedBy::Policy));
        assert_eq!(run.policy_hash, Some(policy.hash()));
        assert!(run.auto);
        assert_eq!(w.trash.tickets().len(), 1, "trash first");
        // No approval record is written: the policy is checked at every apply.
        assert_eq!(w.state.load_approval(&plan.plan_hash).unwrap(), None);

        // The audit log names the policy before the run starts.
        let ev = events(&w);
        let approved = ev
            .iter()
            .position(|e| {
                *e == AuditEvent::PlanApproved {
                    plan_hash: plan.plan_hash.clone(),
                    by: ApprovedBy::Policy,
                    policy_hash: Some(policy.hash()),
                    method: None,
                }
            })
            .expect("policy approval audited");
        assert!(matches!(ev[approved + 1], AuditEvent::RunStarted { .. }));

        // Runs and status show it.
        let summary = &w.engine.list_runs().unwrap()[0];
        assert_eq!(summary.approved_by, Some(ApprovedBy::Policy));
        let state = w.engine.plan_state(&plan).unwrap();
        assert_eq!(state.approval.map(|a| a.by), Some(ApprovedBy::Policy));

        // The used-up rule still holds.
        let err = w.engine.apply(&plan.plan_hash).unwrap_err();
        assert!(matches!(err, EngineError::PlanAlreadyApplied(_)), "{err:?}");
    }

    #[test]
    fn a_plan_file_applied_by_policy_is_stored() {
        // The plan comes from another state directory, as a file would.
        let plan = saved_plan(&FakeWorld::new());
        let w = FakeWorld::new();
        w.fs.add_dir("/home/u/.cache/pip");
        w.fs.add_file("/home/u/.cache/pip/a", 10);
        turn_on(&w, on());
        assert!(w.state.load_plan(&plan.plan_hash).is_err());
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(w.state.load_plan(&plan.plan_hash).unwrap(), plan);
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.approved_by, Some(ApprovedBy::Policy));
    }

    #[test]
    fn a_human_approval_wins_and_is_recorded_as_such() {
        let w = FakeWorld::new();
        turn_on(&w, on());
        let plan = saved_plan(&w);
        w.engine
            .approve(&plan.plan_hash, &FakeApprover::approving(ApprovedBy::Gui))
            .unwrap();
        let report = w.engine.apply(&plan.plan_hash).unwrap();
        let run = w.state.load_run(&report.run_id).unwrap();
        assert_eq!(run.approved_by, Some(ApprovedBy::Gui));
        assert_eq!(run.policy_hash, None);
        assert!(!run.auto);
    }

    #[test]
    fn expired_off_and_unreadable_policies_cover_nothing() {
        let w = FakeWorld::new();
        turn_on(
            &w,
            PolicySettings {
                expires_at: Some(FAKE_EPOCH.plus_hours(1)),
                ..on()
            },
        );
        let plan = saved_plan(&w);
        assert!(w.engine.policy_coverage(&plan).is_ok());
        w.clock.advance_hours(1);
        assert_eq!(w.engine.policy_status().state, PolicyState::Expired);
        assert_eq!(gaps(&w, &plan), vec![PolicyGap::PolicyExpired]);
        let err = w.engine.apply(&plan.plan_hash).unwrap_err();
        assert!(matches!(
            &err,
            EngineError::PendingApproval { policy_gaps, .. } if policy_gaps == &[PolicyGap::PolicyExpired]
        ));

        w.state.set_policy_unreadable();
        assert_eq!(w.engine.policy_status().state, PolicyState::Invalid);
        assert_eq!(gaps(&w, &plan), vec![PolicyGap::PolicyInvalid]);

        // A document of an unknown version is not trusted either.
        let mut odd = Policy::new(&on(), FAKE_EPOCH, HumanSurface::Tty);
        odd.schema = "kitx9-sweep/policy@2".into();
        w.state.save_policy(&odd).unwrap();
        assert_eq!(w.engine.policy_status().state, PolicyState::Invalid);
        assert_eq!(gaps(&w, &plan), vec![PolicyGap::PolicyInvalid]);
        assert!(w.engine.list_runs().unwrap().is_empty());
    }

    #[test]
    fn guard_rails_user_data_native_and_size() {
        // A user data item: Xcode archives on macOS.
        let mac = FakeWorld::macos();
        let user = real_plan(&mac, "/Users/u/Library/Developer/Xcode/Archives/a");
        assert_eq!(user.items[0].item.risk, Risk::UserData);
        // A native command: the Go build cache.
        let n = FakeWorld::new();
        let native = real_plan(&n, "/home/u/.cache/go-build/a");
        assert!(matches!(
            native.items[0].action,
            PlanAction::NativeCommand { .. }
        ));
        let w = FakeWorld::new();
        let plan = saved_plan(&w);

        for world in [&mac, &n, &w] {
            turn_on(world, on());
        }
        assert_eq!(gaps(&mac, &user), vec![PolicyGap::UserDataItem]);
        assert_eq!(gaps(&n, &native), vec![PolicyGap::NativeCommandItem]);
        assert!(w.engine.policy_coverage(&plan).is_ok());

        let wide = PolicySettings {
            allow_user_data: true,
            allow_native_commands: true,
            ..on()
        };
        turn_on(&mac, wide);
        turn_on(&n, wide);
        assert!(mac.engine.policy_coverage(&user).is_ok());
        assert!(n.engine.policy_coverage(&native).is_ok());

        // max_bytes: within is covered, over is not; it reaches apply.
        let size = kitx9_sweep_core::policy::plan_bytes(&plan);
        assert!(size > 0);
        w.engine
            .narrow_policy(
                &PolicySettings {
                    max_bytes: Some(size - 1),
                    ..on()
                },
                HumanSurface::Tty,
            )
            .unwrap();
        assert_eq!(gaps(&w, &plan), vec![PolicyGap::OverMaxBytes]);
        let err = w.engine.apply(&plan.plan_hash).unwrap_err();
        let doc = err.pending(Lang::En).unwrap();
        assert_eq!(doc.policy_gaps[0].code, PolicyGap::OverMaxBytes);
        assert!(!doc.policy_gaps[0].message.is_empty());
        turn_on(
            &w,
            PolicySettings {
                max_bytes: Some(size),
                ..on()
            },
        );
        assert!(w.engine.policy_coverage(&plan).is_ok());
        w.engine.apply(&plan.plan_hash).unwrap();
    }

    #[test]
    fn a_failed_audit_write_stops_a_policy_apply() {
        let w = FakeWorld::new();
        turn_on(&w, on());
        let plan = saved_plan(&w);
        w.audit.set_failing(true);
        let err = w.engine.apply(&plan.plan_hash).unwrap_err();
        assert!(matches!(err, EngineError::AuditUnavailable(_)), "{err:?}");
        assert!(w.engine.list_runs().unwrap().is_empty());
        assert!(w.trash.tickets().is_empty());
        // Changing the policy is audited first too.
        let err = w.engine.turn_off_policy(HumanSurface::Tty).unwrap_err();
        assert!(matches!(err, EngineError::AuditUnavailable(_)), "{err:?}");
        assert_eq!(w.engine.policy_status().state, PolicyState::On);
    }
}
