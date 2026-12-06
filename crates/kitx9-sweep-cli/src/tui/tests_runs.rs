//! Snapshot and unit tests for the Runs screen.

use std::path::Path;

use crossterm::event::KeyCode;
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Plan, PlanAction, PlanHash, PlanItem,
    Risk, RuleId, Run, RunEntry, RunId, RunOutcome, RunStatus, TicketSkipReason, TicketState,
};
use kitx9_sweep_engine::Config;
use kitx9_sweep_engine::ports::{Clock, StateStore, Trash};
use kitx9_sweep_engine::usecases::purge::PurgeRequest;
use ratatui::style::Color;

use super::app::Screen;
use super::testing::{Call, FakeBackend, Harness, assert_snapshot};
use super::theme::Theme;

const KIB: u64 = 1024;
const MIB: u64 = 1024 * 1024;

/// Seeds three runs at different timestamps:
/// - `run-001` (oldest, tty): trashed + native + skipped (Partial)
/// - `run-002` (middle, policy): already undone (Undone)
/// - `run-003` (newest, tui): two trashed items (Completed)
fn seed_sample_runs(backend: &FakeBackend) {
    let w = &backend.world;
    let t0 = w.clock.now();

    // Run 1: oldest, tty-approved, mixed entries (trashed, native, skipped).
    let native_item = Item {
        id: ItemId("native-1".into()),
        path: "/home/u/go/pkg/mod".into(),
        category: Category::Go,
        risk: Risk::Redownload,
        bytes: Bytes {
            bytes_logical: 4 * MIB,
            bytes_reclaimable: 4 * MIB,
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
    let plan1 = Plan::new(
        Os::Linux,
        t0,
        vec![PlanItem {
            item: native_item,
            action: PlanAction::NativeCommand {
                program: "go".into(),
                args: vec!["clean".into(), "-modcache".into()],
            },
        }],
    );
    w.state.save_plan(&plan1).unwrap();
    w.state
        .save_approval(&Approval::new(
            plan1.plan_hash.clone(),
            ApprovedBy::Tty,
            t0,
            t0.plus_hours(24),
        ))
        .unwrap();

    w.fs.add_file("/home/u/.npm/_cacache", 1536 * KIB);
    let t1_ticket = w
        .trash
        .move_to_trash(Path::new("/home/u/.npm/_cacache"), t0, 1536 * KIB)
        .unwrap();

    let mut run1 = Run::new(RunId("run-001".into()), plan1.plan_hash.clone(), t0);
    run1.status = RunStatus::Partial;
    run1.entries = vec![
        RunEntry {
            item_id: ItemId("item-npm".into()),
            path: "/home/u/.npm/_cacache".into(),
            outcome: RunOutcome::Trashed { ticket: t1_ticket },
        },
        RunEntry {
            item_id: ItemId("native-1".into()),
            path: "/home/u/go/pkg/mod".into(),
            outcome: RunOutcome::NativeCommandRan { exit_status: 0 },
        },
        RunEntry {
            item_id: ItemId("item-ff".into()),
            path: "/home/u/.cache/mozilla/firefox".into(),
            outcome: RunOutcome::Skipped {
                reason: SkipReason::Held,
            },
        },
    ];
    run1.finished_at = Some(t0);
    w.state.save_run(&run1).unwrap();

    // Run 2: middle, policy-approved, already undone.
    w.clock.advance_hours(2);
    let t1 = w.clock.now();
    let hash2 = PlanHash("b".repeat(64));
    w.state
        .save_approval(&Approval::new(
            hash2.clone(),
            ApprovedBy::Policy {
                policy_hash: "p1234567".into(),
            },
            t1,
            t1.plus_hours(24),
        ))
        .unwrap();
    let mut run2 = Run::new(RunId("run-002".into()), hash2, t1);
    run2.status = RunStatus::Undone;
    run2.finished_at = Some(t1);
    w.state.save_run(&run2).unwrap();

    // Run 3: newest, tui-approved, two trashed items.
    w.clock.advance_hours(3);
    let t2 = w.clock.now();
    let hash3 = PlanHash("a1b2c3d4".repeat(8));
    w.state
        .save_approval(&Approval::new(
            hash3.clone(),
            ApprovedBy::Tui,
            t2,
            t2.plus_hours(24),
        ))
        .unwrap();
    w.fs.add_file("/home/u/.cargo/registry", 2 * MIB);
    let t3_a = w
        .trash
        .move_to_trash(Path::new("/home/u/.cargo/registry"), t2, 2 * MIB)
        .unwrap();
    w.fs.add_file("/home/u/.cache/pip", 512 * KIB);
    let t3_b = w
        .trash
        .move_to_trash(Path::new("/home/u/.cache/pip"), t2, 512 * KIB)
        .unwrap();

    let mut run3 = Run::new(RunId("run-003".into()), hash3, t2);
    run3.entries = vec![
        RunEntry {
            item_id: ItemId("item-cargo".into()),
            path: "/home/u/.cargo/registry".into(),
            outcome: RunOutcome::Trashed { ticket: t3_a },
        },
        RunEntry {
            item_id: ItemId("item-pip".into()),
            path: "/home/u/.cache/pip".into(),
            outcome: RunOutcome::Trashed { ticket: t3_b },
        },
    ];
    run3.finished_at = Some(t2);
    w.state.save_run(&run3).unwrap();
}

fn open_runs_harness(with_runs: bool) -> Harness {
    let mut h = Harness::new(vec![]);
    if with_runs {
        seed_sample_runs(&h.backend);
    }
    h.type_str("4");
    h.wait_event();
    assert_eq!(h.app.active, Screen::Runs);
    h
}

// ----- snapshots -----

#[test]
fn snapshot_runs_empty() {
    let h = open_runs_harness(false);
    assert_snapshot("runs_empty", &h.screen(80, 24));
}

#[test]
fn snapshot_runs_list() {
    let h = open_runs_harness(true);
    assert_snapshot("runs_list", &h.screen(80, 24));
}

#[test]
fn snapshot_runs_detail() {
    let mut h = open_runs_harness(true);
    // Move to run-001 (mixed trashed, native, skipped entries) and focus detail pane.
    h.press(KeyCode::Down);
    h.press(KeyCode::Down);
    h.press(KeyCode::Enter);
    assert_snapshot("runs_detail", &h.screen(80, 24));
}

#[test]
fn snapshot_runs_undo_confirm() {
    let mut h = open_runs_harness(true);
    h.type_str("u");
    assert_snapshot("runs_undo_confirm", &h.screen(80, 24));
}

#[test]
fn snapshot_runs_undo_result() {
    let mut h = open_runs_harness(true);
    h.type_str("u");
    h.type_str("y");
    h.wait_event(); // UndoDone
    h.wait_event(); // RunsLoaded (reload after undo)
    assert_snapshot("runs_undo_result", &h.screen(80, 24));
}

#[test]
fn snapshot_runs_purge_confirm() {
    let mut h = open_runs_harness(true);
    h.type_str("P");
    assert_snapshot("runs_purge_confirm", &h.screen(80, 24));
}

// ----- unit tests -----

#[test]
fn runs_listed_newest_first_with_detail_pane() {
    let mut h = open_runs_harness(true);
    let screen = h.screen(80, 24);
    let pos3 = screen.find("run-003").expect("run-003 listed");
    let pos2 = screen.find("run-002").expect("run-002 listed");
    let pos1 = screen.find("run-001").expect("run-001 listed");
    assert!(pos3 < pos2 && pos2 < pos1, "newest first:\n{screen}");
    assert!(screen.contains("tui"));
    assert!(screen.contains("policy"));
    assert!(screen.contains("tty"));
    assert!(screen.contains("~/.cargo/registry"));
    assert!(screen.contains("~/.cache/pip"));

    // Selecting run-001 calls run_detail for run-001 and renders its entries with ~.
    h.press(KeyCode::Down);
    h.press(KeyCode::Down);
    let detail_screen = h.screen(80, 24);
    assert!(detail_screen.contains("~/.npm/_cacache"));
    assert!(detail_screen.contains("~/go/pkg/mod"));
    assert!(detail_screen.contains("~/.cache/mozilla/firefox"));
    assert!(
        h.backend
            .calls()
            .contains(&Call::RunDetail(RunId("run-001".into())))
    );
}

/// The detail pane shows what became of each trashed entry (run@2 state).
#[test]
fn detail_shows_the_per_entry_trash_state() {
    let mut h = open_runs_harness(false);
    seed_sample_runs(&h.backend);
    let w = &h.backend.world;
    let at = w.clock.now();
    let id = RunId("run-003".into());
    let mut run = w.state.load_run(&id).unwrap();
    let states = [
        TicketState::Restored { at },
        TicketState::Skipped {
            at,
            reason: TicketSkipReason::IdentityMismatch,
        },
    ];
    for (entry, state) in run.entries.iter_mut().zip(states) {
        if let RunOutcome::Trashed { ticket } = &mut entry.outcome {
            ticket.state = state;
        }
    }
    w.state.save_run(&run).unwrap();
    // A third entry that was purged, and a fourth that is gone.
    for (path, state) in [
        ("/home/u/a", TicketState::Purged { at, freed_bytes: 1 }),
        ("/home/u/b", TicketState::Gone { at }),
    ] {
        let mut ticket = kitx9_sweep_core::TrashTicket::new(path, "/trash/x", at, 1);
        ticket.state = state;
        run.entries.push(RunEntry {
            item_id: ItemId(path.into()),
            path: path.into(),
            outcome: RunOutcome::Trashed { ticket },
        });
    }
    w.state.save_run(&run).unwrap();

    h.type_str("r");
    h.wait_event();
    h.press(KeyCode::Enter);
    let screen = h.screen(100, 24);
    assert!(screen.contains("restored"), "{screen}");
    assert!(screen.contains("purged"), "{screen}");
    assert!(screen.contains("gone"), "{screen}");
    assert!(screen.contains("left:"), "{screen}");
    assert!(!screen.contains("trashed"), "{screen}");
}

#[test]
fn undo_cancelled_never_calls_backend() {
    let mut h = open_runs_harness(true);
    h.type_str("u");
    h.type_str("n");
    assert!(!h.backend.calls().iter().any(|c| matches!(c, Call::Undo(_))));

    h.type_str("u");
    h.press(KeyCode::Esc);
    assert!(!h.backend.calls().iter().any(|c| matches!(c, Call::Undo(_))));
    assert!(
        !h.app.should_quit,
        "Esc cancels undo confirm without quitting"
    );
}

#[test]
fn undo_called_once_with_selected_id_and_reloads() {
    let mut h = open_runs_harness(true);
    let runs_before = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::Runs)
        .count();

    h.type_str("u");
    h.type_str("y");
    h.wait_event(); // UndoDone
    h.wait_event(); // RunsLoaded

    let undo_calls: Vec<_> = h
        .backend
        .calls()
        .into_iter()
        .filter(|c| matches!(c, Call::Undo(_)))
        .collect();
    assert_eq!(undo_calls, vec![Call::Undo(RunId("run-003".into()))]);

    let runs_after = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::Runs)
        .count();
    assert_eq!(runs_after, runs_before + 1, "reloads runs after undo");

    let text = h.screen(80, 24);
    assert!(text.contains("Restored:"));
    assert!(text.contains("Gone:"));
    assert!(text.contains("Not undoable:"));
    assert!(text.contains("Failed:"));

    // Dismissing the undo result popup returns to the updated list.
    h.press(KeyCode::Esc);
    assert!(!h.app.should_quit);
}

#[test]
fn undone_run_cannot_be_undone_again() {
    let mut h = open_runs_harness(true);
    // Move to run-002 (already undone).
    h.press(KeyCode::Down);
    h.type_str("u");
    assert!(!h.backend.calls().iter().any(|c| matches!(c, Call::Undo(_))));
    let text = h.screen(80, 24);
    assert!(text.contains("already been undone"), "{text}");
}

#[test]
fn purge_never_called_without_exact_confirmation() {
    let mut h = open_runs_harness(true);

    // Lowercase 'p' does nothing.
    h.type_str("p");
    assert!(
        !h.backend
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Purge(_)))
    );

    // Open purge confirm and cancel with Esc.
    h.type_str("P");
    h.press(KeyCode::Esc);
    assert!(!h.app.should_quit);
    assert!(
        !h.backend
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Purge(_)))
    );

    // Open purge confirm and try empty, partial, uppercase, and wrong words.
    h.type_str("P");
    for bad in ["", "purg", "PURGE", "yes"] {
        h.type_str(bad);
        h.press(KeyCode::Enter);
        assert!(
            !h.backend
                .calls()
                .iter()
                .any(|c| matches!(c, Call::Purge(_))),
            "purge must not run for {bad:?}"
        );
        for _ in 0..bad.len() {
            h.press(KeyCode::Backspace);
        }
    }

    // Typing global keys inside purge confirm does not quit or switch tabs.
    h.type_str("q1?");
    assert!(!h.app.should_quit && !h.app.help_open);
    assert_eq!(h.app.active, Screen::Runs);
    h.press(KeyCode::Esc);
    assert!(
        !h.backend
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Purge(_)))
    );
}

#[test]
fn purge_confirmed_calls_backend_once_and_reloads() {
    let mut h = open_runs_harness(true);
    // Advance clock past 72h retention so run-003's items are eligible.
    h.backend.world.clock.advance_hours(80);

    h.type_str("P");
    h.type_str("purge");
    h.press(KeyCode::Enter);
    h.wait_event(); // PurgeDone
    h.wait_event(); // RunsLoaded

    let purge_calls: Vec<_> = h
        .backend
        .calls()
        .into_iter()
        .filter(|c| matches!(c, Call::Purge(_)))
        .collect();
    // The TUI runs on a terminal, so its purges are marked as such.
    let expected = PurgeRequest {
        is_tty: true,
        ..PurgeRequest::default()
    };
    assert_eq!(purge_calls, vec![Call::Purge(expected)]);
    assert!(h.screen(80, 24).contains("Purged 3 item(s)"));
}

#[test]
fn purge_uses_the_configured_retention() {
    let mut h = open_runs_harness(true);
    h.backend.set_config(Config {
        purge_retention_hours: 168,
        ..Config::default()
    });
    // Past the default retention, not past the configured one.
    h.backend.world.clock.advance_hours(80);

    h.type_str("P");
    let dialog = h.screen(80, 24);
    assert!(
        dialog.contains("168") && !dialog.contains("72 hours"),
        "{dialog}"
    );
    h.type_str("purge");
    h.press(KeyCode::Enter);
    h.wait_event(); // PurgeDone
    h.wait_event(); // RunsLoaded

    let calls: Vec<_> = h
        .backend
        .calls()
        .into_iter()
        .filter_map(|c| match c {
            Call::Purge(r) => Some(r),
            _ => None,
        })
        .collect();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].retention_hours, 168);
    assert!(h.backend.world.trash.purged().is_empty());
    let notice = h.screen(160, 24);
    assert!(notice.contains("168h retention"), "{notice}");
}

#[test]
fn r_reloads_runs_from_backend() {
    let mut h = open_runs_harness(true);
    let before = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::Runs)
        .count();
    h.type_str("r");
    h.wait_event();
    let after = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::Runs)
        .count();
    assert_eq!(after, before + 1);
}

#[test]
fn runs_no_color_renders_without_any_color() {
    let mut h = Harness::with_theme(vec![], Theme::plain());
    seed_sample_runs(&h.backend);
    h.type_str("4");
    h.wait_event();
    for key in [None, Some('u'), Some('P')] {
        if let Some(c) = key {
            h.press(KeyCode::Esc);
            h.type_str(&c.to_string());
        }
        let buf = h.draw(80, 24);
        for cell in buf.content() {
            assert_eq!(cell.fg, Color::Reset, "fg of {:?}", cell.symbol());
            assert_eq!(cell.bg, Color::Reset, "bg of {:?}", cell.symbol());
        }
    }
}

#[test]
fn runs_fits_tiny_terminals_without_panicking() {
    let mut h = open_runs_harness(true);
    for (w, ht) in [(1, 1), (20, 5), (40, 10), (80, 24), (200, 60)] {
        h.draw(w, ht);
        h.type_str("u");
        h.draw(w, ht);
        h.press(KeyCode::Esc);
        h.type_str("P");
        h.draw(w, ht);
        h.press(KeyCode::Esc);
    }
}
