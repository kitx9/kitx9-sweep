//! Snapshot and behaviour tests for the Approve screen.

use crossterm::event::KeyCode;
use kitx9_sweep_core::{ApprovedBy, PlanHash};
use kitx9_sweep_engine::ports::{Clock, StateStore};

use super::app::Screen;
use super::testing::{Harness, assert_snapshot, sample_items};

/// A plan of the npm cache (trash) and the pnpm store (native command),
/// stored but not approved. Both paths exist in the fake file system.
fn make_plan(h: &Harness) -> PlanHash {
    for path in ["/home/u/.npm/_cacache", "/home/u/.local/share/pnpm/store"] {
        h.backend.world.fs.add_dir(path);
    }
    h.backend
        .world
        .tools
        .respond("pnpm", &["store", "prune"], 0, "");
    let ids: Vec<_> = sample_items()
        .into_iter()
        .filter(|i| i.path.ends_with("_cacache") || i.path.ends_with("pnpm/store"))
        .map(|i| i.id)
        .collect();
    use crate::tui::backend::TuiBackend;
    let plan = h.backend.plan_selected(&ids).unwrap().plan;
    assert!(plan.items.iter().any(|p| !p.action.undoable()));
    plan.plan_hash
}

/// Opens the Approve screen on `hash`, as after making a plan on Scan.
fn open(h: &mut Harness, hash: &PlanHash) {
    h.app.plan_hash = Some(hash.clone());
    h.press(KeyCode::Tab);
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::Tab);
    assert_eq!(h.app.active, Screen::Approve);
}

fn wrong_code(hash: &PlanHash) -> &'static str {
    if hash.confirmation_code() == "0000" {
        "1111"
    } else {
        "0000"
    }
}

fn approve(h: &mut Harness, hash: &PlanHash) {
    h.type_str(&hash.confirmation_code());
    h.press(KeyCode::Enter);
}

fn stored_approval(h: &Harness, hash: &PlanHash) -> Option<kitx9_sweep_core::Approval> {
    h.backend.world.state.load_approval(hash).unwrap()
}

#[test]
fn snapshot_no_plan() {
    let mut h = Harness::new(sample_items());
    h.type_str("3");
    assert_snapshot("approve_no_plan", &h.screen(80, 24));
}

#[test]
fn snapshot_picker() {
    let mut h = Harness::new(sample_items());
    make_plan(&h);
    h.type_str("3");
    assert_snapshot("approve_picker", &h.screen(80, 24));
    h.press(KeyCode::Enter);
    assert!(h.app.plan_hash.is_some(), "Enter opens the picked plan");
    assert_snapshot("approve_pending", &h.screen(80, 24));
}

#[test]
fn snapshot_pending_plan() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    assert_snapshot("approve_pending_120x30", &h.screen(120, 30));
}

#[test]
fn snapshot_wrong_code() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    h.type_str(wrong_code(&hash));
    h.press(KeyCode::Enter);
    assert_snapshot("approve_wrong_code", &h.screen(80, 24));
}

#[test]
fn snapshot_locked() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    for _ in 0..3 {
        h.type_str(wrong_code(&hash));
        h.press(KeyCode::Enter);
    }
    assert_snapshot("approve_locked", &h.screen(80, 24));
}

#[test]
fn snapshot_approved() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    approve(&mut h, &hash);
    assert_snapshot("approve_approved", &h.screen(80, 24));
}

#[test]
fn snapshot_applied_report() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    approve(&mut h, &hash);
    h.type_str("a");
    h.wait_event();
    assert_snapshot("approve_applied", &h.screen(80, 24));
}

#[test]
fn snapshot_expired() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    h.backend.world.clock.advance_hours(25);
    open(&mut h, &hash);
    assert_snapshot("approve_expired", &h.screen(80, 24));
}

#[test]
fn snapshot_already_applied() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    approve(&mut h, &hash);
    h.type_str("a");
    h.wait_event();
    // A fresh view of the same plan, as after restarting the TUI.
    h.app.screens.approve = Default::default();
    h.press(KeyCode::Tab);
    h.press(KeyCode::BackTab);
    assert_eq!(h.app.active, Screen::Approve);
    assert_snapshot("approve_already_applied", &h.screen(80, 24));
}

#[test]
fn fits_tiny_terminals_without_panicking() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    for (w, ht) in [(1, 1), (20, 5), (40, 10), (200, 60)] {
        h.draw(w, ht);
    }
}

#[test]
fn wrong_code_records_nothing() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    for _ in 0..2 {
        h.type_str(wrong_code(&hash));
        h.press(KeyCode::Enter);
        assert_eq!(h.app.screens.approve.typed_for_test(), "", "input cleared");
    }
    // An incomplete code is not submitted and is not an attempt.
    h.type_str("ab");
    h.press(KeyCode::Enter);
    assert_eq!(h.app.screens.approve.typed_for_test(), "AB");
    assert_eq!(stored_approval(&h, &hash), None);
    assert!(h.backend.world.audit.records().is_empty());
}

#[test]
fn correct_code_records_a_tui_approval() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    // Lower case is accepted, like in the TTY.
    h.type_str(&hash.confirmation_code().to_lowercase());
    h.press(KeyCode::Enter);
    let a = stored_approval(&h, &hash).expect("approval stored");
    assert_eq!(a.by, ApprovedBy::Tui);
    assert_eq!(a.plan_hash, hash);
    assert!(h.screen(80, 24).contains("Approved by tui"));
}

#[test]
fn three_wrong_codes_lock_the_plan_even_for_the_right_code() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    for _ in 0..3 {
        h.type_str(wrong_code(&hash));
        h.press(KeyCode::Enter);
    }
    assert!(h.screen(80, 24).contains("locked"));
    approve(&mut h, &hash);
    assert_eq!(stored_approval(&h, &hash), None);
    // Leaving and coming back via Tab does not unlock it.
    for expected in [Screen::Runs, Screen::Scan, Screen::Plan, Screen::Approve] {
        h.press(KeyCode::Tab);
        assert_eq!(h.app.active, expected);
    }
    approve(&mut h, &hash);
    assert_eq!(stored_approval(&h, &hash), None);
}

#[test]
fn the_code_is_shown_but_the_input_starts_empty() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    let code = hash.confirmation_code();
    open(&mut h, &hash);
    assert_eq!(h.app.screens.approve.typed_for_test(), "");
    let screen = h.screen(80, 24);
    assert!(screen.contains("[ ____ ]"), "{screen}");
    assert!(
        screen.contains(&format!(
            "Type {code} and press Enter to approve this plan. Esc cancels."
        )),
        "{screen}"
    );
    assert!(!screen.contains(&format!("[ {code} ]")));
    // Enter on an empty input approves nothing.
    h.press(KeyCode::Enter);
    assert_eq!(stored_approval(&h, &hash), None);
    // The input takes at most four characters.
    h.type_str("123456789");
    assert_eq!(h.app.screens.approve.typed_for_test().len(), 4);
}

#[test]
fn apply_only_after_approval() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    // `a` is a hex digit here: it is part of the code, not an apply.
    h.type_str("a");
    assert_eq!(h.app.screens.approve.typed_for_test(), "A");
    assert!(h.backend.world.engine.list_runs().unwrap().is_empty());
    assert!(h.rx.try_recv().is_err(), "nothing was started");
    h.press(KeyCode::Esc);

    approve(&mut h, &hash);
    h.type_str("a");
    h.wait_event();
    let runs = h.backend.world.engine.list_runs().unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].plan_hash, hash);
    assert_eq!(runs[0].approved_by, Some(ApprovedBy::Tui));
}

#[test]
fn expired_plans_cannot_be_approved() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    h.backend.world.clock.advance_hours(25);
    open(&mut h, &hash);
    assert!(h.screen(80, 24).contains("expired"));
    approve(&mut h, &hash);
    assert_eq!(stored_approval(&h, &hash), None);
}

#[test]
fn the_report_offers_the_runs_screen() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    approve(&mut h, &hash);
    h.type_str("a");
    h.wait_event();
    h.type_str("r");
    assert_eq!(h.app.active, Screen::Runs);
}

#[test]
fn an_apply_that_finds_no_valid_approval_shows_waiting_not_an_error() {
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    // An approval that runs out long before the plan does.
    let now = h.backend.world.clock.now();
    h.backend
        .world
        .state
        .save_approval(&kitx9_sweep_core::Approval::new(
            hash.clone(),
            ApprovedBy::Tui,
            now,
            now.plus_hours(1),
        ))
        .unwrap();
    open(&mut h, &hash);
    assert!(h.screen(80, 24).contains("Approved"));
    h.backend.world.clock.advance_hours(2);
    h.type_str("a");
    h.wait_event();
    let screen = h.screen(120, 30);
    assert!(screen.contains("Waiting for approval"), "{screen}");
    assert!(screen.contains(&hash.confirmation_code()), "{screen}");
    assert!(!screen.contains("pending_approval"), "{screen}");
    assert!(!screen.contains("Apply failed"), "{screen}");
    assert!(h.backend.world.engine.list_runs().unwrap().is_empty());
    // The code entry is back, so the human can approve again.
    approve(&mut h, &hash);
    assert!(stored_approval(&h, &hash).is_some_and(|a| a.expires_at > h.backend.world.clock.now()));
}

#[test]
fn the_lock_is_the_engines_and_survives_reopening_the_plan() {
    use crate::tui::backend::TuiBackend;
    let mut h = Harness::new(sample_items());
    let hash = make_plan(&h);
    open(&mut h, &hash);
    for _ in 0..3 {
        h.type_str(wrong_code(&hash));
        h.press(KeyCode::Enter);
    }
    let status = h.backend.approval_attempts(&hash);
    assert!(status.locked && status.attempts_left == 0);
    h.press(KeyCode::Esc);
    h.app.plan_hash = Some(hash.clone());
    for _ in 0..4 {
        h.press(KeyCode::Tab);
    }
    assert_eq!(h.app.active, Screen::Approve);
    assert!(h.screen(80, 24).contains("locked"));
}
