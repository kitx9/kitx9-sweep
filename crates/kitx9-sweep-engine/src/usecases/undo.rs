//! `undo`: restore what a run moved to the trash.

use kitx9_sweep_core::audit::{AuditEvent, AuditRecord};
use kitx9_sweep_core::{
    ExitCode, ItemId, RunId, RunOutcome, RunStatus, TicketSkipReason, TicketState,
};

use crate::usecases::ticket::TicketCheck;
use crate::{Engine, EngineError, PortError};

/// Outcome of attempting to undo one entry of a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UndoOutcome {
    /// The trashed item was restored to its original path.
    Restored,
    /// An earlier undo already restored it.
    AlreadyRestored,
    /// The trashed item is no longer in the trash (e.g. already purged or removed).
    Gone,
    /// Native cleanup commands cannot be undone.
    NotUndoable,
    /// The entry was skipped or failed during apply, so nothing was trashed.
    NothingToUndo,
    /// Left in the trash: the object at the trash path is not provably the
    /// one this run trashed.
    Skipped { reason: TicketSkipReason },
    /// Restoring the item failed (e.g. original path is occupied or I/O error).
    Failed { detail: String },
}

/// Per-entry result recorded by [`Engine::undo`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoEntry {
    pub item_id: ItemId,
    pub path: String,
    pub outcome: UndoOutcome,
}

/// Result of undoing a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndoReport {
    pub run_id: RunId,
    pub status: RunStatus,
    pub restored_count: u64,
    pub gone_count: u64,
    pub not_undoable_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub entries: Vec<UndoEntry>,
}

impl UndoReport {
    /// Returns `true` when at least one entry could not be restored.
    pub fn is_partial(&self) -> bool {
        self.gone_count > 0
            || self.failed_count > 0
            || self.not_undoable_count > 0
            || self.skipped_count > 0
    }

    /// Exit code for this undo report: `0` on full restore, `3` on partial restore.
    pub fn exit_code(&self) -> ExitCode {
        if self.is_partial() {
            ExitCode::Partial
        } else {
            ExitCode::Success
        }
    }
}

impl Engine {
    /// Restores every trashed entry of `run_id` in reverse order.
    ///
    /// An entry is restored only when the object at its trash path is the
    /// one recorded at trash time (see [`TrashTicket`](kitx9_sweep_core::TrashTicket));
    /// otherwise it is skipped and left where it is. The audit record is
    /// written after that check and before the restore. Each entry's new
    /// state is saved in the run at once, so entries restored, purged, gone
    /// or skipped earlier are not touched again. Native commands cannot be
    /// undone and are reported as [`UndoOutcome::NotUndoable`].
    pub fn undo(&self, run_id: &RunId) -> Result<UndoReport, EngineError> {
        let mut run = self.ports().state.load_run(run_id)?;

        let mut entries = Vec::with_capacity(run.entries.len());
        let mut restored_count = 0u64;
        let mut gone_count = 0u64;
        let mut not_undoable_count = 0u64;
        let mut skipped_count = 0u64;
        let mut failed_count = 0u64;

        for idx in (0..run.entries.len()).rev() {
            let entry = &run.entries[idx];
            let (item_id, path) = (entry.item_id.clone(), entry.path.clone());
            let mut new_state = None;
            let outcome = match &entry.outcome {
                RunOutcome::Trashed { ticket } => match &ticket.state {
                    TicketState::Restored { .. } => UndoOutcome::AlreadyRestored,
                    TicketState::Purged { .. } | TicketState::Gone { .. } => {
                        gone_count += 1;
                        UndoOutcome::Gone
                    }
                    TicketState::Skipped { reason, .. } => {
                        skipped_count += 1;
                        UndoOutcome::Skipped { reason: *reason }
                    }
                    TicketState::InTrash => {
                        let now = self.ports().clock.now();
                        match self.check_ticket(ticket) {
                            TicketCheck::Gone => {
                                gone_count += 1;
                                new_state = Some(TicketState::Gone { at: now });
                                UndoOutcome::Gone
                            }
                            TicketCheck::Skip(reason) => {
                                skipped_count += 1;
                                if reason != TicketSkipReason::IdentityUnreadable {
                                    new_state = Some(TicketState::Skipped { at: now, reason });
                                }
                                UndoOutcome::Skipped { reason }
                            }
                            TicketCheck::Ours => {
                                let record = AuditRecord {
                                    at: now,
                                    event: AuditEvent::Undo {
                                        run_id: run.id.clone(),
                                        path: path.clone(),
                                    },
                                };
                                self.ports()
                                    .audit
                                    .append(&record)
                                    .map_err(|e| EngineError::AuditUnavailable(e.to_string()))?;

                                match self.ports().trash.restore(ticket) {
                                    Ok(()) => {
                                        restored_count += 1;
                                        new_state = Some(TicketState::Restored {
                                            at: self.ports().clock.now(),
                                        });
                                        UndoOutcome::Restored
                                    }
                                    Err(PortError::NotFound(_)) => {
                                        gone_count += 1;
                                        new_state = Some(TicketState::Gone { at: now });
                                        UndoOutcome::Gone
                                    }
                                    Err(e) => {
                                        failed_count += 1;
                                        UndoOutcome::Failed {
                                            detail: e.to_string(),
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                RunOutcome::NativeCommandRan { .. } => {
                    not_undoable_count += 1;
                    UndoOutcome::NotUndoable
                }
                RunOutcome::Skipped { .. } | RunOutcome::Failed { .. } => {
                    UndoOutcome::NothingToUndo
                }
            };
            if let Some(state) = new_state
                && let RunOutcome::Trashed { ticket } = &mut run.entries[idx].outcome
            {
                ticket.state = state;
                self.ports().state.save_run(&run)?;
            }
            entries.push(UndoEntry {
                item_id,
                path,
                outcome,
            });
        }

        let is_partial =
            gone_count > 0 || failed_count > 0 || not_undoable_count > 0 || skipped_count > 0;
        let status = if !is_partial {
            run.status = RunStatus::Undone;
            RunStatus::Undone
        } else {
            if restored_count > 0 && run.status != RunStatus::Undone {
                run.status = RunStatus::Partial;
            }
            RunStatus::Partial
        };

        self.ports().state.save_run(&run)?;

        Ok(UndoReport {
            run_id: run.id,
            status,
            restored_count,
            gone_count,
            not_undoable_count,
            skipped_count,
            failed_count,
            entries,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kitx9_sweep_core::audit::AuditEvent;
    use kitx9_sweep_core::run::SkipReason;
    use kitx9_sweep_core::{
        ExitCode, ItemId, PlanHash, Run, RunEntry, RunId, RunOutcome, RunStatus,
    };

    use super::*;
    use crate::ports::{Clock, StateStore, Trash};
    use crate::testing::FakeWorld;
    use crate::usecases::purge::PurgeRequest;

    fn seed_trashed_run(w: &FakeWorld, id: &str, paths: &[(&str, u64)]) -> Run {
        let mut run = Run::new(RunId(id.into()), PlanHash("a".repeat(64)), w.clock.now());
        for (idx, (path, size)) in paths.iter().enumerate() {
            w.fs.add_file(path, *size);
            let ticket = w
                .trash
                .move_to_trash(Path::new(path), w.clock.now(), *size)
                .unwrap();
            run.entries.push(RunEntry {
                item_id: ItemId(format!("item-{idx}")),
                path: (*path).to_owned(),
                outcome: RunOutcome::Trashed { ticket },
            });
        }
        run.finished_at = Some(w.clock.now());
        w.state.save_run(&run).unwrap();
        run
    }

    #[test]
    fn undo_round_trip_restores_in_reverse_order_and_audits_first() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(
            &w,
            "run-001",
            &[
                ("/home/u/.cache/first", 100),
                ("/home/u/.cache/second", 200),
            ],
        );
        assert!(!w.fs.exists(Path::new("/home/u/.cache/first")));
        assert!(!w.fs.exists(Path::new("/home/u/.cache/second")));

        let report = w.engine.undo(&run.id).unwrap();
        assert_eq!(report.status, RunStatus::Undone);
        assert_eq!(report.exit_code(), ExitCode::Success);
        assert!(!report.is_partial());
        assert_eq!(report.restored_count, 2);
        assert_eq!(report.gone_count, 0);
        assert_eq!(report.not_undoable_count, 0);
        assert_eq!(report.failed_count, 0);

        // Restored in reverse order: second then first.
        assert_eq!(report.entries[0].path, "/home/u/.cache/second");
        assert_eq!(report.entries[0].outcome, UndoOutcome::Restored);
        assert_eq!(report.entries[1].path, "/home/u/.cache/first");
        assert_eq!(report.entries[1].outcome, UndoOutcome::Restored);

        // Both files exist again and trash is empty.
        assert!(w.fs.exists(Path::new("/home/u/.cache/first")));
        assert!(w.fs.exists(Path::new("/home/u/.cache/second")));
        assert!(w.trash.tickets().is_empty());

        // Audit records were written in reverse order too.
        let audit_paths: Vec<String> = w
            .audit
            .records()
            .into_iter()
            .filter_map(|r| match r.event {
                AuditEvent::Undo { path, .. } => Some(path),
                _ => None,
            })
            .collect();
        assert_eq!(
            audit_paths,
            vec!["/home/u/.cache/second", "/home/u/.cache/first"]
        );

        // Saved run is marked Undone.
        let saved = w.state.load_run(&run.id).unwrap();
        assert_eq!(saved.status, RunStatus::Undone);
    }

    #[test]
    fn undo_after_purge_reports_gone_and_exits_partial() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(&w, "run-002", &[("/home/u/.cache/old", 500)]);

        // Advance past retention and purge.
        w.clock.advance_hours(73);
        let purged = w.engine.purge(&PurgeRequest::default()).unwrap();
        assert_eq!(purged.purged_items, 1);
        assert_eq!(purged.freed_bytes, 500);

        // Undo now sees the item is gone.
        let report = w.engine.undo(&run.id).unwrap();
        assert!(report.is_partial());
        assert_eq!(report.exit_code(), ExitCode::Partial);
        assert_eq!(report.exit_code().code(), 3);
        assert_eq!(report.restored_count, 0);
        assert_eq!(report.gone_count, 1);
        assert_eq!(report.entries[0].outcome, UndoOutcome::Gone);
        assert!(!w.fs.exists(Path::new("/home/u/.cache/old")));
    }

    #[test]
    fn undo_reports_native_command_as_not_undoable_and_exits_partial() {
        let w = FakeWorld::new();
        let mut run = seed_trashed_run(&w, "run-003", &[("/home/u/.cache/a", 128)]);
        run.entries.push(RunEntry {
            item_id: ItemId("native-1".into()),
            path: "/home/u/go/pkg/mod".into(),
            outcome: RunOutcome::NativeCommandRan { exit_status: 0 },
        });
        run.entries.push(RunEntry {
            item_id: ItemId("skipped-1".into()),
            path: "/home/u/.cache/held".into(),
            outcome: RunOutcome::Skipped {
                reason: SkipReason::Held,
            },
        });
        w.state.save_run(&run).unwrap();

        let report = w.engine.undo(&run.id).unwrap();
        assert!(report.is_partial());
        assert_eq!(report.exit_code(), ExitCode::Partial);
        assert_eq!(report.restored_count, 1);
        assert_eq!(report.not_undoable_count, 1);
        assert_eq!(report.entries[0].outcome, UndoOutcome::NothingToUndo);
        assert_eq!(report.entries[1].outcome, UndoOutcome::NotUndoable);
        assert_eq!(report.entries[2].outcome, UndoOutcome::Restored);
        assert!(w.fs.exists(Path::new("/home/u/.cache/a")));
    }

    #[test]
    fn undo_stops_when_audit_fails_and_restores_nothing() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(&w, "run-004", &[("/home/u/.cache/a", 64)]);
        w.audit.set_failing(true);

        let err = w.engine.undo(&run.id).unwrap_err();
        assert!(matches!(err, EngineError::AuditUnavailable(_)));
        // Item was NOT restored because audit failed first.
        assert!(!w.fs.exists(Path::new("/home/u/.cache/a")));
        assert_eq!(w.trash.tickets().len(), 1);
    }

    #[test]
    fn undo_partial_when_original_path_occupied() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(
            &w,
            "run-005",
            &[("/home/u/.cache/ok", 50), ("/home/u/.cache/occupied", 50)],
        );
        // Recreate the occupied path so restore fails for it.
        w.fs.add_file("/home/u/.cache/occupied", 10);

        let report = w.engine.undo(&run.id).unwrap();
        assert!(report.is_partial());
        assert_eq!(report.exit_code(), ExitCode::Partial);
        assert_eq!(report.restored_count, 1);
        assert_eq!(report.failed_count, 1);
        assert!(matches!(
            report.entries[0].outcome,
            UndoOutcome::Failed { .. }
        ));
        assert_eq!(report.entries[1].outcome, UndoOutcome::Restored);
        assert!(w.fs.exists(Path::new("/home/u/.cache/ok")));
    }

    fn undo_records(w: &FakeWorld) -> usize {
        w.audit
            .records()
            .iter()
            .filter(|r| matches!(r.event, AuditEvent::Undo { .. }))
            .count()
    }

    #[test]
    fn reused_trash_name_is_never_restored() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(&w, "run-006", &[("/home/u/.cache/pip", 64)]);
        let RunOutcome::Trashed { ticket } = &run.entries[0].outcome else {
            unreachable!()
        };
        // The trash was emptied and the user's own item took the name.
        w.fs.remove_tree(Path::new(&ticket.trash_path));
        w.fs.add_file(&ticket.trash_path, 5);

        let report = w.engine.undo(&run.id).unwrap();
        assert_eq!(report.restored_count, 0);
        assert_eq!(report.skipped_count, 1);
        assert_eq!(report.exit_code(), ExitCode::Partial);
        assert_eq!(
            report.entries[0].outcome,
            UndoOutcome::Skipped {
                reason: TicketSkipReason::IdentityMismatch
            }
        );
        assert!(!w.fs.exists("/home/u/.cache/pip"));
        assert!(w.fs.exists(&ticket.trash_path));
        assert_eq!(undo_records(&w), 0, "nothing logged for a skip");
    }

    #[test]
    fn identityless_ticket_is_never_restored() {
        let w = FakeWorld::new();
        let mut run = seed_trashed_run(&w, "run-007", &[("/home/u/.cache/a", 64)]);
        if let RunOutcome::Trashed { ticket } = &mut run.entries[0].outcome {
            ticket.identity = None;
        }
        w.state.save_run(&run).unwrap();
        let report = w.engine.undo(&run.id).unwrap();
        assert_eq!(
            report.entries[0].outcome,
            UndoOutcome::Skipped {
                reason: TicketSkipReason::IdentityUnknown
            }
        );
        assert!(!w.fs.exists("/home/u/.cache/a"));
    }

    #[test]
    fn second_undo_skips_restored_entries() {
        let w = FakeWorld::new();
        let run = seed_trashed_run(
            &w,
            "run-008",
            &[("/home/u/.cache/ok", 50), ("/home/u/.cache/occupied", 50)],
        );
        w.fs.add_file("/home/u/.cache/occupied", 10);
        let first = w.engine.undo(&run.id).unwrap();
        assert_eq!(first.restored_count, 1);
        assert_eq!(undo_records(&w), 2);

        // The user clears the way; the second undo restores only the rest.
        w.fs.remove_tree(Path::new("/home/u/.cache/occupied"));
        let second = w.engine.undo(&run.id).unwrap();
        assert_eq!(second.restored_count, 1);
        assert_eq!(second.status, RunStatus::Undone);
        assert_eq!(second.exit_code(), ExitCode::Success);
        assert_eq!(second.entries[1].outcome, UndoOutcome::AlreadyRestored);
        assert_eq!(undo_records(&w), 3);
        assert!(w.fs.exists("/home/u/.cache/occupied"));

        let saved = w.state.load_run(&run.id).unwrap();
        assert_eq!(saved.status, RunStatus::Undone);
        assert_eq!(saved.pending_trash(), 0);
        for e in &saved.entries {
            let RunOutcome::Trashed { ticket } = &e.outcome else {
                unreachable!()
            };
            assert!(matches!(ticket.state, TicketState::Restored { .. }));
        }
    }

    #[test]
    fn undo_unknown_run_returns_not_found() {
        let w = FakeWorld::new();
        let err = w.engine.undo(&RunId("missing".into())).unwrap_err();
        assert!(matches!(err, EngineError::Port(PortError::NotFound(_))));
    }
}
