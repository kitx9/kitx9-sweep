//! Wrong-code limits for human approval surfaces (TUI, desktop).
//!
//! [`ApprovalAttempts`] counts wrong confirmation codes per plan, keyed by
//! the normalized plan hash, and locks a plan after [`MAX_WRONG_CODES`].
//! [`Engine::approve_with_attempts`] reserves an attempt atomically before
//! the approver is asked, so parallel submissions cannot get extra guesses,
//! and gives it back when the failure was not a wrong code. The count lives
//! in memory only: restarting the surface clears every lock.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::{Approval, PlanHash};

use crate::ports::Approver;
use crate::{Engine, EngineError};

/// Wrong confirmation codes allowed per plan before it is locked.
pub const MAX_WRONG_CODES: u8 = 3;

/// How many wrong codes a plan can still take.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttemptStatus {
    pub attempts_left: u8,
    pub locked: bool,
}

/// In-memory count of wrong confirmation codes per plan. Cheap to clone;
/// clones share the count.
#[derive(Debug, Clone, Default)]
pub struct ApprovalAttempts {
    wrong: Arc<Mutex<HashMap<String, u8>>>,
}

impl ApprovalAttempts {
    /// Plan hashes are lowercase hex; case or padding must not open a
    /// second counter for the same plan.
    pub fn normalize(hash: &str) -> String {
        hash.trim().to_ascii_lowercase()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, u8>> {
        self.wrong.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Refuses when the plan is at the limit, otherwise reserves one
    /// attempt, in one step.
    fn reserve(&self, key: &str) -> bool {
        let mut map = self.lock();
        let n = map.entry(key.to_owned()).or_insert(0);
        if *n >= MAX_WRONG_CODES {
            return false;
        }
        *n += 1;
        true
    }

    /// Gives a reserved attempt back.
    fn release(&self, key: &str) {
        if let Some(n) = self.lock().get_mut(key) {
            *n = n.saturating_sub(1);
        }
    }

    fn clear(&self, key: &str) {
        self.lock().remove(key);
    }

    /// Runs `f` as one attempt under `key`: refused with
    /// [`EngineError::ApprovalLocked`] at the limit, the attempt kept on a
    /// wrong code ([`EngineError::ApprovalDenied`]), given back on any other
    /// failure, and the count cleared on success.
    pub(crate) fn attempt<T>(
        &self,
        key: &str,
        f: impl FnOnce() -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        let key = Self::normalize(key);
        if !self.reserve(&key) {
            return Err(EngineError::ApprovalLocked);
        }
        match f() {
            Ok(v) => {
                self.clear(&key);
                Ok(v)
            }
            Err(err) => {
                if !matches!(err, EngineError::ApprovalDenied) {
                    self.release(&key);
                }
                Err(err)
            }
        }
    }

    /// The attempts left for plan `hash` (any case or padding), or for the
    /// policy under [`crate::usecases::policy::POLICY_ATTEMPTS_KEY`].
    pub fn status(&self, hash: &str) -> AttemptStatus {
        let used = self
            .lock()
            .get(&Self::normalize(hash))
            .copied()
            .unwrap_or(0)
            .min(MAX_WRONG_CODES);
        AttemptStatus {
            attempts_left: MAX_WRONG_CODES - used,
            locked: used >= MAX_WRONG_CODES,
        }
    }
}

impl Engine {
    /// [`Engine::approve`] under a wrong-code limit. A locked plan is
    /// refused with [`EngineError::ApprovalLocked`] before the approver is
    /// asked. Only a wrong code ([`EngineError::ApprovalDenied`]) uses an
    /// attempt up; a success clears the count.
    pub fn approve_with_attempts(
        &self,
        attempts: &ApprovalAttempts,
        hash: &str,
        approver: &dyn Approver,
    ) -> Result<Approval, EngineError> {
        let key = ApprovalAttempts::normalize(hash);
        attempts.attempt(&key, || self.approve(&PlanHash(key.clone()), approver))
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::ApprovedBy;

    use super::*;
    use crate::ports::StateStore;
    use crate::testing::{FakeApprover, FakeWorld};
    use crate::usecases::plan::PlanRequest;

    fn saved_plan(w: &FakeWorld) -> PlanHash {
        w.fs.add_dir("/home/u/.cache/go-build");
        w.fs.add_file("/home/u/.cache/go-build/a", 10);
        let out = w.engine.plan(&PlanRequest::default()).unwrap();
        assert!(out.saved);
        out.plan.plan_hash
    }

    #[test]
    fn locks_after_three_wrong_codes_even_for_the_right_one() {
        let w = FakeWorld::new();
        let hash = saved_plan(&w);
        let attempts = ApprovalAttempts::default();
        for left in (0..MAX_WRONG_CODES).rev() {
            let err = w
                .engine
                .approve_with_attempts(&attempts, hash.as_str(), &FakeApprover::denying())
                .unwrap_err();
            assert!(matches!(err, EngineError::ApprovalDenied), "{err:?}");
            assert_eq!(attempts.status(hash.as_str()).attempts_left, left);
        }
        assert!(attempts.status(hash.as_str()).locked);
        let approver = FakeApprover::approving(ApprovedBy::Tui);
        let err = w
            .engine
            .approve_with_attempts(&attempts, hash.as_str(), &approver)
            .unwrap_err();
        assert!(matches!(err, EngineError::ApprovalLocked), "{err:?}");
        assert_eq!(approver.requests(), 0);
        assert_eq!(w.state.load_approval(&hash).unwrap(), None);
        assert!(!attempts.status("other").locked);
    }

    #[test]
    fn keys_by_the_normalized_hash() {
        let w = FakeWorld::new();
        let hash = saved_plan(&w);
        let attempts = ApprovalAttempts::default();
        let upper = format!(" {} ", hash.as_str().to_uppercase());
        w.engine
            .approve_with_attempts(&attempts, &upper, &FakeApprover::denying())
            .unwrap_err();
        assert_eq!(attempts.status(hash.as_str()).attempts_left, 2);
        assert_eq!(attempts.status(&upper).attempts_left, 2);
    }

    #[test]
    fn other_failures_give_the_attempt_back_and_success_clears() {
        let w = FakeWorld::new();
        let hash = saved_plan(&w);
        let attempts = ApprovalAttempts::default();
        let unknown = "0".repeat(64);
        w.engine
            .approve_with_attempts(&attempts, &unknown, &FakeApprover::denying())
            .unwrap_err();
        assert_eq!(attempts.status(&unknown).attempts_left, MAX_WRONG_CODES);
        w.engine
            .approve_with_attempts(&attempts, hash.as_str(), &FakeApprover::denying())
            .unwrap_err();
        let a = w
            .engine
            .approve_with_attempts(
                &attempts,
                hash.as_str(),
                &FakeApprover::approving(ApprovedBy::Gui),
            )
            .unwrap();
        assert_eq!(a.by, ApprovedBy::Gui);
        assert_eq!(
            attempts.status(hash.as_str()).attempts_left,
            MAX_WRONG_CODES
        );
    }

    #[test]
    fn parallel_wrong_codes_get_at_most_the_limit() {
        let w = FakeWorld::new();
        let hash = saved_plan(&w);
        let attempts = ApprovalAttempts::default();
        let approver = FakeApprover::denying();
        let reached = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..16)
                .map(|i| {
                    let (w, attempts, hash, approver) = (&w, &attempts, &hash, &approver);
                    let h = if i % 2 == 0 {
                        hash.as_str().to_uppercase()
                    } else {
                        hash.as_str().to_owned()
                    };
                    scope.spawn(move || w.engine.approve_with_attempts(attempts, &h, approver))
                })
                .collect();
            handles
                .into_iter()
                .map(|h| h.join().unwrap().unwrap_err())
                .filter(|e| !matches!(e, EngineError::ApprovalLocked))
                .count()
        });
        assert_eq!(reached, usize::from(MAX_WRONG_CODES));
        assert_eq!(approver.requests(), u32::from(MAX_WRONG_CODES));
        assert!(attempts.status(hash.as_str()).locked);
    }
}
