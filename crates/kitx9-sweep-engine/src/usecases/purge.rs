//! `purge`: permanently delete what this tool moved to the trash.

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::{RunOutcome, RunStatus, TicketSkipReason, TicketState};

use crate::usecases::ticket::TicketCheck;
use crate::{Config, Engine, EngineError, PortError};

/// Default time trashed items are kept before `purge` deletes them. It is
/// also the shortest retention a purge without a human terminal may use.
pub const DEFAULT_RETENTION_HOURS: i64 = 72;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PurgeRequest {
    /// From [`Config::purge_retention_hours`]; build the request with
    /// [`PurgeRequest::from_config`] so every surface uses the same value.
    pub retention_hours: i64,
    /// `--purge-now`: ignore retention.
    pub now: bool,
    /// Whether the caller is a human at an interactive terminal (stdin and
    /// stdout both terminals, or the TUI). An immediate purge (see
    /// [`PurgeRequest::is_immediate`]) is refused without one. Agent,
    /// policy and GUI callers leave it `false`.
    pub is_tty: bool,
}

impl PurgeRequest {
    /// The request a surface sends: retention from `config`, plus the
    /// caller's `--purge-now` flag and terminal state.
    pub fn from_config(config: &Config, now: bool, is_tty: bool) -> Self {
        Self {
            retention_hours: config.purge_retention_hours,
            now,
            is_tty,
        }
    }

    /// Whether this purge may delete items sooner than the default
    /// retention: `--purge-now`, or any retention below
    /// [`DEFAULT_RETENTION_HOURS`] (a config file can set that as easily as
    /// a flag). Such a purge needs a human terminal.
    pub fn is_immediate(&self) -> bool {
        self.now || self.retention_hours < DEFAULT_RETENTION_HOURS
    }
}

impl Default for PurgeRequest {
    fn default() -> Self {
        Self::from_config(&Config::default(), false, false)
    }
}

/// Result of a purge: the core JSON view.
pub use kitx9_sweep_core::output::PurgeReportView as PurgeReport;

impl Engine {
    /// Deletes only trash tickets recorded in runs, older than retention.
    /// Never empties the user's whole trash.
    ///
    /// An immediate purge ([`PurgeRequest::is_immediate`]) without a human
    /// terminal is refused with [`EngineError::PurgeNeedsTty`] before
    /// anything is read or deleted.
    ///
    /// Each ticket is checked first: the object at its trash path must be
    /// the one recorded at trash time, or it is skipped. The audit record is
    /// written only after that check passes, right before the delete, so
    /// nothing is logged for entries that are gone or skipped. Each ticket's
    /// new state is saved in its run at once; restored, purged, gone and
    /// skipped tickets are not touched again.
    pub fn purge(&self, request: &PurgeRequest) -> Result<PurgeReport, EngineError> {
        if request.is_immediate() && !request.is_tty {
            return Err(EngineError::PurgeNeedsTty);
        }

        let now = self.ports().clock.now();
        let retention_hours = request.retention_hours.max(0);
        // A run file that cannot be read is skipped and reported: nothing is
        // deleted for a run this code could not read.
        let scan = self.scan_runs()?;
        let mut report = PurgeReport {
            skipped_runs: scan.skipped,
            ..PurgeReport::default()
        };

        for mut run in scan.runs {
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
        assert!(matches!(err, EngineError::PurgeNeedsTty));
        assert_eq!(err.code(), kitx9_sweep_core::ErrorCode::PurgeNeedsTty);
        assert_eq!(w.trash.tickets().len(), 1);
        assert!(w.trash.purged().is_empty());
        assert!(w.audit.records().is_empty());
    }

    #[test]
    fn any_retention_below_the_default_is_an_immediate_purge() {
        for hours in [0, 1, 24, DEFAULT_RETENTION_HOURS - 1, -5] {
            let w = FakeWorld::new();
            seed_run_with_ticket(&w, "run-1", "/home/u/.cache/young", 400);
            // Old enough for the short retention, not for the default one.
            w.clock.advance_hours(DEFAULT_RETENTION_HOURS - 1);
            let config = Config {
                purge_retention_hours: hours,
                ..Config::default()
            };

            // Without a human terminal: refused, nothing read or deleted.
            let request = PurgeRequest::from_config(&config, false, false);
            assert!(request.is_immediate(), "{hours}");
            let err = w.engine.purge(&request).unwrap_err();
            assert!(matches!(err, EngineError::PurgeNeedsTty), "{hours}");
            assert!(w.trash.purged().is_empty());
            assert!(w.audit.records().is_empty());
            let run = w.state.load_run(&RunId("run-1".into())).unwrap();
            assert!(matches!(
                &run.entries[0].outcome,
                RunOutcome::Trashed { ticket } if ticket.is_in_trash()
            ));

            // At a terminal the short retention applies.
            let report = w
                .engine
                .purge(&PurgeRequest::from_config(&config, false, true))
                .unwrap();
            assert_eq!(report.purged_items, 1, "{hours}");
        }
    }

    #[test]
    fn default_or_longer_retention_needs_no_terminal() {
        for hours in [DEFAULT_RETENTION_HOURS, 168] {
            let w = FakeWorld::new();
            seed_run_with_ticket(&w, "run-1", "/home/u/.cache/old", 400);
            let config = Config {
                purge_retention_hours: hours,
                ..Config::default()
            };
            let request = PurgeRequest::from_config(&config, false, false);
            assert!(!request.is_immediate());

            w.clock.advance_hours(hours - 1);
            assert_eq!(w.engine.purge(&request).unwrap().skipped_young, 1);
            w.clock.advance_hours(1);
            assert_eq!(w.engine.purge(&request).unwrap().purged_items, 1);
        }
        // The flag alone still needs a terminal.
        let flagged = PurgeRequest::from_config(&Config::default(), true, false);
        assert!(flagged.is_immediate());
        assert_eq!(
            PurgeRequest::default(),
            PurgeRequest::from_config(&Config::default(), false, false)
        );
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

        w.clock.advance_hours(72);
        let young = w
            .engine
            .purge(&PurgeRequest {
                retention_hours: 96,
                ..PurgeRequest::default()
            })
            .unwrap();
        assert_eq!(young.purged_items, 0);
        assert_eq!(young.skipped_young, 1);

        w.clock.advance_hours(24);
        let ready = w
            .engine
            .purge(&PurgeRequest {
                retention_hours: 96,
                ..PurgeRequest::default()
            })
            .unwrap();
        assert_eq!(ready.purged_items, 1);
        assert_eq!(ready.freed_bytes, 256);
    }

    #[test]
    fn an_unreadable_run_is_reported_and_nothing_is_deleted_for_it() {
        let w = FakeWorld::new();
        seed_run_with_ticket(&w, "run-1", "/home/u/.cache/a", 300);
        w.state.add_unreadable_run("run-bad");
        w.clock.advance_hours(80);
        let report = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(report.purged_items, 1, "the readable run is still purged");
        assert_eq!(report.skipped_runs.len(), 1);
        assert_eq!(report.skipped_runs[0].id.0, "run-bad");
        assert_eq!(w.trash.purged().len(), 1);
    }
}
