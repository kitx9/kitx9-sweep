//! `purge`: permanently delete what this tool moved to the trash.

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::{RunOutcome, RunStatus, TicketSkipReason, TicketState};

use crate::usecases::ticket::TicketCheck;
use crate::{Engine, EngineError, PortError};

/// Default time trashed items are kept before `purge` deletes them.
pub const DEFAULT_RETENTION_HOURS: i64 = 72;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeRequest {
    pub retention_hours: i64,
    /// `--purge-now`: ignore retention. Humans only (TTY required); agent
    /// and policy surfaces never set it.
    pub now: bool,
    /// Whether the caller is an interactive human terminal. Must be `true`
    /// when `now` is set; defaults to `false` so non-TTY/agent callers are
    /// refused by default.
    pub is_tty: bool,
}

impl Default for PurgeRequest {
    fn default() -> Self {
        Self {
            retention_hours: DEFAULT_RETENTION_HOURS,
            now: false,
            is_tty: false,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgeReport {
    pub purged_items: u64,
    pub freed_bytes: u64,
    pub skipped_young: u64,
    /// Entries left alone because the object at the trash path is not
    /// provably the one this tool trashed.
    pub skipped_identity: u64,
    /// Entries no longer in the trash (emptied or restored by hand).
    pub gone: u64,
}

impl Engine {
    /// Deletes only trash tickets recorded in runs, older than retention.
    /// Never empties the user's whole trash.
    ///
    /// Each ticket is checked first: the object at its trash path must be
    /// the one recorded at trash time, or it is skipped. The audit record is
    /// written only after that check passes, right before the delete, so
    /// nothing is logged for entries that are gone or skipped. Each ticket's
    /// new state is saved in its run at once; restored, purged, gone and
    /// skipped tickets are not touched again.
    pub fn purge(&self, request: &PurgeRequest) -> Result<PurgeReport, EngineError> {
        if request.now && !request.is_tty {
            return Err(EngineError::ApprovalNeedsTty);
        }

        let now = self.ports().clock.now();
        let retention_hours = request.retention_hours.max(0);
        let run_ids = self.ports().state.list_runs()?;
        let mut report = PurgeReport::default();

        for run_id in run_ids {
            let mut run = self.ports().state.load_run(&run_id)?;
            if run.status == RunStatus::Undone {
                continue;
            }
            for idx in 0..run.entries.len() {
                let RunOutcome::Trashed { ticket } = &run.entries[idx].outcome else {
                    continue;
                };
                if !ticket.is_in_trash() {
                    continue;
                }
                if !request.now {
                    let eligible_at = ticket.trashed_at.plus_hours(retention_hours);
                    if now < eligible_at {
                        report.skipped_young += 1;
                        continue;
                    }
                }

                let new_state = match self.check_ticket(ticket) {
                    TicketCheck::Gone => {
                        report.gone += 1;
                        TicketState::Gone { at: now }
                    }
                    TicketCheck::Skip(reason) => {
                        report.skipped_identity += 1;
                        if reason == TicketSkipReason::IdentityUnreadable {
                            // Not final: try again next time.
                            continue;
                        }
                        TicketState::Skipped { at: now, reason }
                    }
                    TicketCheck::Ours => {
                        let record = AuditRecord {
                            at: now,
                            event: AuditEvent::Purge {
                                path: ticket.original_path.clone(),
                                bytes: ticket.bytes_reclaimable,
                            },
                        };
                        self.ports()
                            .audit
                            .append(&record)
                            .map_err(|e| EngineError::AuditUnavailable(e.to_string()))?;

                        match self.ports().trash.purge(ticket) {
                            Ok(freed) => {
                                report.purged_items += 1;
                                report.freed_bytes = report.freed_bytes.saturating_add(freed);
                                TicketState::Purged {
                                    at: now,
                                    freed_bytes: freed,
                                }
                            }
                            Err(PortError::NotFound(_)) => {
                                // Removed between the check and the delete.
                                report.gone += 1;
                                TicketState::Gone { at: now }
                            }
                            Err(e) => return Err(EngineError::Port(e)),
                        }
                    }
                };
                if let RunOutcome::Trashed { ticket } = &mut run.entries[idx].outcome {
                    ticket.state = new_state;
                }
                self.ports().state.save_run(&run)?;
            }
        }

        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kitx9_sweep_core::audit::AuditEvent;
    use kitx9_sweep_core::{ItemId, PlanHash, Run, RunEntry, RunId, RunOutcome};

    use super::*;
    use crate::ports::{Clock, StateStore, Trash};
    use crate::testing::FakeWorld;

    fn seed_run_with_ticket(w: &FakeWorld, id: &str, path: &str, size: u64) -> Run {
        w.fs.add_file(path, size);
        let ticket = w
            .trash
            .move_to_trash(Path::new(path), w.clock.now(), size)
            .unwrap();
        let mut run = Run::new(RunId(id.into()), PlanHash("b".repeat(64)), w.clock.now());
        run.entries.push(RunEntry {
            item_id: ItemId("item-0".into()),
            path: path.to_owned(),
            outcome: RunOutcome::Trashed { ticket },
        });
        run.finished_at = Some(w.clock.now());
        w.state.save_run(&run).unwrap();
        run
    }

    #[test]
    fn purge_skips_young_tickets_and_deletes_old_ones() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-old", "/home/u/.cache/old", 1000);

        w.clock.advance_hours(50);
        seed_run_with_ticket(&w, "run-young", "/home/u/.cache/young", 2000);

        // At +72h from run-old, run-old is 72h old (eligible) and run-young is 22h old (too young).
        w.clock.advance_hours(22);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 1);
        assert_eq!(report.freed_bytes, 1000);
        assert_eq!(report.skipped_young, 1);

        // Only the old ticket was purged; the young ticket remains in trash.
        assert_eq!(w.trash.purged().len(), 1);
        assert_eq!(w.trash.purged()[0].original_path, "/home/u/.cache/old");
        assert_eq!(w.trash.tickets().len(), 1);
        assert_eq!(w.trash.tickets()[0].original_path, "/home/u/.cache/young");

        // Audit recorded the purge.
        assert!(w.audit.records().iter().any(|r| matches!(
            &r.event,
            AuditEvent::Purge { path, bytes } if path == "/home/u/.cache/old" && *bytes == 1000
        )));
    }

    #[test]
    fn purge_now_refused_without_tty() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/young", 400);

        let err = w
            .engine
            .purge(&PurgeRequest {
                now: true,
                is_tty: false,
                ..PurgeRequest::default()
            })
            .unwrap_err();
        assert!(matches!(err, EngineError::ApprovalNeedsTty));
        assert_eq!(w.trash.tickets().len(), 1);
        assert!(w.trash.purged().is_empty());
        assert!(w.audit.records().is_empty());
    }

    #[test]
    fn purge_now_allowed_with_tty_deletes_young_tickets() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/young", 400);

        let report = w
            .engine
            .purge(&PurgeRequest {
                now: true,
                is_tty: true,
                ..PurgeRequest::default()
            })
            .unwrap();
        assert_eq!(report.purged_items, 1);
        assert_eq!(report.freed_bytes, 400);
        assert_eq!(report.skipped_young, 0);
        assert!(w.trash.tickets().is_empty());
    }

    #[test]
    fn purge_never_touches_other_trash_contents() {
        let w = FakeWorld::new();
        // A file in the trash that was NOT put there by any kitx9-sweep run.
        w.fs.add_file("/.fake-trash/unrelated-user-file", 9999);
        // Another ticket in FakeTrash that is not recorded in StateStore.
        w.fs.add_file("/home/u/user-doc", 500);
        let _untracked = w
            .trash
            .move_to_trash(Path::new("/home/u/user-doc"), w.clock.now(), 500)
            .unwrap();

        seed_run_with_ticket(&w, "run-own", "/home/u/.cache/own", 300);

        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 1);
        assert_eq!(report.freed_bytes, 300);

        // Both the unrelated file and the untracked trash item are untouched.
        assert!(w.fs.exists(Path::new("/.fake-trash/unrelated-user-file")));
        assert_eq!(w.trash.tickets().len(), 1);
        assert_eq!(w.trash.tickets()[0].original_path, "/home/u/user-doc");
    }

    #[test]
    fn purge_stops_when_audit_fails_and_deletes_nothing() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/old", 300);
        w.clock.advance_hours(80);
        w.audit.set_failing(true);

        let err = w.engine.purge(&PurgeRequest::default()).unwrap_err();
        assert!(matches!(err, EngineError::AuditUnavailable(_)));
        assert_eq!(w.trash.tickets().len(), 1);
        assert!(w.trash.purged().is_empty());
    }

    #[test]
    fn purge_is_idempotent_when_ticket_already_purged() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/old", 300);
        w.clock.advance_hours(80);

        let first = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(first.purged_items, 1);
        assert_eq!(first.freed_bytes, 300);

        let second = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(second.purged_items, 0);
        assert_eq!(second.freed_bytes, 0);
    }

    fn purge_records(w: &FakeWorld) -> Vec<String> {
        w.audit
            .records()
            .into_iter()
            .filter_map(|r| match r.event {
                AuditEvent::Purge { path, .. } => Some(path),
                _ => None,
            })
            .collect()
    }

    fn ticket_state(w: &FakeWorld, run_id: &str, idx: usize) -> TicketState {
        let run = w.state.load_run(&RunId(run_id.into())).unwrap();
        match &run.entries[idx].outcome {
            RunOutcome::Trashed { ticket } => ticket.state.clone(),
            o => panic!("{o:?}"),
        }
    }

    #[test]
    fn reused_trash_name_is_never_purged_or_logged() {
        let w = FakeWorld::new();
        let run = seed_run_with_ticket(&w, "run-1", "/home/u/.cache/pip", 300);
        let RunOutcome::Trashed { ticket } = &run.entries[0].outcome else {
            unreachable!()
        };
        // The user empties the trash, then trashes their own `pip` folder,
        // which lands under the same name.
        w.fs.remove_tree(Path::new(&ticket.trash_path));
        w.fs.add_file(format!("{}/mine.txt", ticket.trash_path), 777);
        w.clock.advance_hours(80);

        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 0);
        assert_eq!(report.skipped_identity, 1);
        assert!(w.trash.purged().is_empty());
        assert!(w.fs.exists(format!("{}/mine.txt", ticket.trash_path)));
        assert!(purge_records(&w).is_empty(), "nothing logged for a skip");
        assert!(matches!(
            ticket_state(&w, "run-1", 0),
            TicketState::Skipped {
                reason: TicketSkipReason::IdentityMismatch,
                ..
            }
        ));
        // Final: the next purge does not look at it again.
        let again = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(again, PurgeReport::default());
    }

    #[test]
    fn changed_or_identityless_tickets_are_skipped() {
        let w = FakeWorld::new();
        let run = seed_run_with_ticket(&w, "run-1", "/home/u/.cache/a", 300);
        let RunOutcome::Trashed { ticket } = &run.entries[0].outcome else {
            unreachable!()
        };
        w.fs.set_mtime(&ticket.trash_path, kitx9_sweep_core::Timestamp(5));

        // A ticket written before identities were recorded.
        let mut old = seed_run_with_ticket(&w, "run-2", "/home/u/.cache/b", 300);
        if let RunOutcome::Trashed { ticket } = &mut old.entries[0].outcome {
            ticket.identity = None;
        }
        w.state.save_run(&old).unwrap();

        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 0);
        assert_eq!(report.skipped_identity, 2);
        assert!(w.trash.purged().is_empty());
        assert!(purge_records(&w).is_empty());
        assert!(matches!(
            ticket_state(&w, "run-2", 0),
            TicketState::Skipped {
                reason: TicketSkipReason::IdentityUnknown,
                ..
            }
        ));
    }

    #[test]
    fn unreadable_identity_is_skipped_but_retried() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/a", 300);
        w.fs.deny("/.fake-trash");
        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.skipped_identity, 1);
        assert!(w.trash.purged().is_empty());
        assert_eq!(ticket_state(&w, "run-1", 0), TicketState::InTrash);
    }

    #[test]
    fn gone_tickets_are_marked_and_not_logged() {
        let w = FakeWorld::new();
        let run = seed_run_with_ticket(&w, "run-1", "/home/u/.cache/a", 300);
        let RunOutcome::Trashed { ticket } = &run.entries[0].outcome else {
            unreachable!()
        };
        w.fs.remove_tree(Path::new(&ticket.trash_path));
        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.gone, 1);
        assert_eq!(report.purged_items, 0);
        assert!(purge_records(&w).is_empty());
        assert!(matches!(
            ticket_state(&w, "run-1", 0),
            TicketState::Gone { .. }
        ));
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 0);
    }

    #[test]
    fn purge_twice_marks_purged_and_logs_once() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/old", 300);
        w.clock.advance_hours(80);
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 300);

        let first = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(first.purged_items, 1);
        assert!(matches!(
            ticket_state(&w, "run-1", 0),
            TicketState::Purged {
                freed_bytes: 300,
                ..
            }
        ));
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 0);

        let second = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(second, PurgeReport::default());
        assert_eq!(purge_records(&w).len(), 1);
    }

    #[test]
    fn partial_undo_then_purge_skips_restored_entries() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/a", 100);
        w.fs.add_file("/home/u/.cache/b", 200);
        let mut run = Run::new(
            RunId("run-1".into()),
            PlanHash("b".repeat(64)),
            w.clock.now(),
        );
        for (i, p) in ["/home/u/.cache/a", "/home/u/.cache/b"].iter().enumerate() {
            let ticket = w
                .trash
                .move_to_trash(Path::new(p), w.clock.now(), 100 * (i as u64 + 1))
                .unwrap();
            run.entries.push(RunEntry {
                item_id: ItemId(format!("item-{i}")),
                path: (*p).to_owned(),
                outcome: RunOutcome::Trashed { ticket },
            });
        }
        w.state.save_run(&run).unwrap();

        // `b` cannot be restored: its original path is taken again.
        w.fs.add_file("/home/u/.cache/b", 1);
        let undo = w.engine.undo(&run.id).unwrap();
        assert_eq!(undo.restored_count, 1);
        assert_eq!(undo.failed_count, 1);
        assert!(matches!(
            ticket_state(&w, "run-1", 0),
            TicketState::Restored { .. }
        ));
        assert_eq!(ticket_state(&w, "run-1", 1), TicketState::InTrash);
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 200);

        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 1);
        assert_eq!(report.freed_bytes, 200);
        // The restored file is untouched and nothing was logged for it.
        assert!(w.fs.exists("/home/u/.cache/a"));
        assert_eq!(purge_records(&w), ["/home/u/.cache/b"]);
        assert_eq!(w.engine.list_runs().unwrap()[0].pending_trash, 0);
    }

    #[test]
    fn purge_respects_custom_retention_hours() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/item", 256);

        w.clock.advance_hours(24);
        let young = w
            .engine
            .purge(&PurgeRequest {
                retention_hours: 48,
                ..PurgeRequest::default()
            })
            .unwrap();
        assert_eq!(young.purged_items, 0);
        assert_eq!(young.skipped_young, 1);

        w.clock.advance_hours(24);
        let ready = w
            .engine
            .purge(&PurgeRequest {
                retention_hours: 48,
                ..PurgeRequest::default()
            })
            .unwrap();
        assert_eq!(ready.purged_items, 1);
        assert_eq!(ready.freed_bytes, 256);
    }
}
