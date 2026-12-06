//! Snapshot and key-handling tests for the Plan screen.

use crossterm::event::KeyCode;
use kitx9_sweep_core::{
    Approval, ApprovedBy, Category, Os, Plan, PlanAction, PlanItem, Risk, Timestamp,
};
use kitx9_sweep_engine::ports::{Clock, StateStore};
use ratatui::style::Color;

use super::app::Screen;
use super::testing::{Call, Harness, assert_snapshot, item};
use super::theme::Theme;

fn plan_item_trash(path: &str, category: Category, rule: &str, risk: Risk, mib: u64) -> PlanItem {
    let mut it = item(path, category, rule, risk, mib);
    it.cost_key = Some(format!("rule.{rule}.cost"));
    PlanItem {
        item: it,
        action: PlanAction::Trash,
    }
}

fn plan_item_native(
    path: &str,
    category: Category,
    rule: &str,
    risk: Risk,
    mib: u64,
    program: &str,
    args: &[&str],
) -> PlanItem {
    let mut it = item(path, category, rule, risk, mib);
    it.bytes.estimate = true;
    it.cost_key = Some(format!("rule.{rule}.cost"));
    PlanItem {
        item: it,
        action: PlanAction::NativeCommand {
            program: program.to_owned(),
            args: args.iter().map(|s| (*s).to_owned()).collect(),
        },
    }
}

fn save_plan(h: &Harness, created_at: Timestamp, items: Vec<PlanItem>) -> Plan {
    let plan = Plan::new(Os::Linux, created_at, items);
    h.backend.world.state.save_plan(&plan).unwrap();
    plan
}

fn open_plan_screen(h: &mut Harness) {
    h.press(KeyCode::Char('2'));
    assert_eq!(h.app.active, Screen::Plan);
}

// ----- snapshots -----

#[test]
fn snapshot_plan_empty() {
    let mut h = Harness::new(vec![]);
    open_plan_screen(&mut h);
    assert_snapshot("plan_empty", &h.screen(80, 24));
}

#[test]
fn snapshot_plan_pending() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let mut est = plan_item_trash(
        "/home/u/.cargo/registry",
        Category::Rust,
        "rust.cargo-registry",
        Risk::Redownload,
        800,
    );
    est.item.bytes.estimate = true;
    save_plan(
        &h,
        t0,
        vec![
            plan_item_trash(
                "/home/u/.npm/_cacache",
                Category::Node,
                "node.npm-cache",
                Risk::Regenerable,
                1536,
            ),
            est,
        ],
    );
    // Advance 1 hour so the relative expiry reads "in 23 h".
    h.backend.world.clock.advance_hours(1);
    open_plan_screen(&mut h);
    assert_snapshot("plan_pending", &h.screen(80, 24));
}

#[test]
fn snapshot_plan_approved() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let plan = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            1536,
        )],
    );
    h.backend.world.clock.advance_hours(1);
    let now = h.backend.world.clock.now();
    let approval = Approval::new(
        plan.plan_hash.clone(),
        ApprovedBy::Tui,
        now,
        plan.expires_at,
    );
    h.backend.world.state.save_approval(&approval).unwrap();
    open_plan_screen(&mut h);
    assert_snapshot("plan_approved", &h.screen(80, 24));
}

#[test]
fn snapshot_plan_expired() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            1536,
        )],
    );
    h.backend.world.clock.advance_hours(25);
    open_plan_screen(&mut h);
    assert_snapshot("plan_expired", &h.screen(80, 24));
}

#[test]
fn snapshot_plan_not_undoable() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    save_plan(
        &h,
        t0,
        vec![
            plan_item_trash(
                "/home/u/.npm/_cacache",
                Category::Node,
                "node.npm-cache",
                Risk::Regenerable,
                1536,
            ),
            plan_item_native(
                "/home/u/.local/share/pnpm/store",
                Category::Node,
                "node.pnpm-store",
                Risk::Redownload,
                3072,
                "pnpm",
                &["store", "prune"],
            ),
        ],
    );
    h.backend.world.clock.advance_hours(1);
    open_plan_screen(&mut h);
    assert_snapshot("plan_not_undoable", &h.screen(80, 24));
}

#[test]
fn snapshot_plan_help_overlay() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            1536,
        )],
    );
    open_plan_screen(&mut h);
    h.type_str("?");
    assert_snapshot("plan_help_overlay", &h.screen(80, 24));
}

// ----- key handling and behavior -----

#[test]
fn selects_app_plan_hash_first_and_shows_agent_plans() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let older = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    // An agent creates a newer plan in the shared state dir.
    let agent_plan = save_plan(
        &h,
        t0.plus_hours(1),
        vec![plan_item_trash(
            "/home/u/.cargo/registry",
            Category::Rust,
            "rust.cargo-registry",
            Risk::Redownload,
            800,
        )],
    );
    h.app.plan_hash = Some(older.plan_hash.clone());
    open_plan_screen(&mut h);

    let text = h.screen(80, 24);
    assert!(text.contains(&older.plan_hash.as_str()[..8]), "{text}");
    assert!(text.contains(&agent_plan.plan_hash.as_str()[..8]), "{text}");
    // Detail pane shows the plan from `app.plan_hash` first.
    assert!(text.contains(&older.plan_hash.as_str()[..12]), "{text}");
    assert!(text.contains("~/.npm/_cacache"), "{text}");
}

#[test]
fn up_down_select_plans_and_load_detail() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let older = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    let newer = save_plan(
        &h,
        t0.plus_hours(1),
        vec![plan_item_trash(
            "/home/u/.cargo/registry",
            Category::Rust,
            "rust.cargo-registry",
            Risk::Redownload,
            800,
        )],
    );
    open_plan_screen(&mut h);
    // Newest plan is first by default.
    assert!(h.screen(80, 24).contains(&newer.plan_hash.as_str()[..12]));

    h.press(KeyCode::Down);
    assert!(h.screen(80, 24).contains(&older.plan_hash.as_str()[..12]));
    assert!(
        h.backend
            .calls()
            .contains(&Call::StoredPlan(older.plan_hash.clone()))
    );

    h.press(KeyCode::Up);
    assert!(h.screen(80, 24).contains(&newer.plan_hash.as_str()[..12]));
}

#[test]
fn left_right_and_hl_switch_between_list_and_items() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let p1 = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    let p2 = save_plan(
        &h,
        t0.plus_hours(1),
        vec![
            plan_item_trash(
                "/home/u/.cargo/registry",
                Category::Rust,
                "rust.cargo-registry",
                Risk::Redownload,
                800,
            ),
            plan_item_trash(
                "/home/u/.cache/go-build",
                Category::Go,
                "go.build-cache",
                Risk::Regenerable,
                400,
            ),
        ],
    );
    open_plan_screen(&mut h);
    assert!(h.screen(80, 24).contains(&p2.plan_hash.as_str()[..12]));

    // Right / l switches focus to the items pane: Down moves within items, not plans.
    h.press(KeyCode::Right);
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::Down);
    assert!(
        h.screen(80, 24).contains(&p2.plan_hash.as_str()[..12]),
        "selected plan stays the same while scrolling items"
    );

    // Left / h switches focus back to the plan list: Down now selects p1.
    h.press(KeyCode::Left);
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::Down);
    assert!(h.screen(80, 24).contains(&p1.plan_hash.as_str()[..12]));

    // `l` and `h` work identically to Right and Left.
    h.press(KeyCode::Char('l'));
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::Down);
    assert!(h.screen(80, 24).contains(&p1.plan_hash.as_str()[..12]));

    h.press(KeyCode::Char('h'));
    h.press(KeyCode::Up);
    assert!(h.screen(80, 24).contains(&p2.plan_hash.as_str()[..12]));
}

#[test]
fn tab_and_shift_tab_switch_screens_even_with_plans() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    open_plan_screen(&mut h);
    h.press(KeyCode::Tab);
    assert_eq!(h.app.active, Screen::Approve);
    h.press(KeyCode::BackTab);
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::BackTab);
    assert_eq!(h.app.active, Screen::Scan);
}

#[test]
fn enter_on_pending_plan_opens_approve_with_plan_hash() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let plan = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    open_plan_screen(&mut h);
    h.press(KeyCode::Enter);
    assert_eq!(h.app.active, Screen::Approve);
    assert_eq!(h.app.plan_hash, Some(plan.plan_hash));
}

#[test]
fn enter_on_approved_or_expired_stays_on_plan() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let approved_plan = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    let approval = Approval::new(
        approved_plan.plan_hash.clone(),
        ApprovedBy::Tui,
        t0,
        approved_plan.expires_at,
    );
    h.backend.world.state.save_approval(&approval).unwrap();

    open_plan_screen(&mut h);
    h.press(KeyCode::Enter);
    assert_eq!(h.app.active, Screen::Plan);
    assert!(h.screen(80, 24).contains("already approved"));

    // Advance past expiry and reload.
    h.backend.world.clock.advance_hours(25);
    h.type_str("r");
    h.press(KeyCode::Enter);
    assert_eq!(h.app.active, Screen::Plan);
    assert!(h.screen(80, 24).contains("expired"));
}

#[test]
fn r_reloads_plans_including_newly_saved_agent_plan() {
    let mut h = Harness::new(vec![]);
    open_plan_screen(&mut h);
    assert!(h.screen(80, 24).contains("No saved plans"));

    let t0 = h.backend.world.clock.now();
    let plan = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    h.type_str("r");
    assert!(h.screen(80, 24).contains(&plan.plan_hash.as_str()[..12]));
    let list_calls = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::ListPlans)
        .count();
    assert!(list_calls >= 2);
}

#[test]
fn d_hides_expired_plan_view_only_and_refuses_active() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let expired = save_plan(
        &h,
        t0,
        vec![plan_item_trash(
            "/home/u/.npm/_cacache",
            Category::Node,
            "node.npm-cache",
            Risk::Regenerable,
            512,
        )],
    );
    h.backend.world.clock.advance_hours(25);
    let now = h.backend.world.clock.now();
    let active = save_plan(
        &h,
        now,
        vec![plan_item_trash(
            "/home/u/.cargo/registry",
            Category::Rust,
            "rust.cargo-registry",
            Risk::Redownload,
            800,
        )],
    );

    open_plan_screen(&mut h);
    // Active plan is selected first (newest): `d` refuses to hide it.
    h.type_str("d");
    assert!(h.screen(80, 24).contains("Only expired plans"));
    assert!(h.screen(80, 24).contains(&active.plan_hash.as_str()[..8]));

    // Move to the expired plan and press `d`: hidden from view only.
    h.press(KeyCode::Down);
    assert!(h.screen(80, 24).contains(&expired.plan_hash.as_str()[..12]));
    h.type_str("d");
    assert!(!h.screen(80, 24).contains(&expired.plan_hash.as_str()[..8]));

    // Reloading keeps it hidden, and the state store still has the file.
    h.type_str("r");
    assert!(!h.screen(80, 24).contains(&expired.plan_hash.as_str()[..8]));
    assert!(
        h.backend.world.state.load_plan(&expired.plan_hash).is_ok(),
        "hiding never deletes the plan file"
    );
}

#[test]
fn plan_meta_wraps_long_totals_without_clipping() {
    let mut h = Harness::new(vec![]);
    let t0 = h.backend.world.clock.now();
    let mut items = Vec::new();
    for i in 0..10 {
        items.push(plan_item_native(
            &format!("/home/u/.cache/item-{i}"),
            Category::Node,
            "node.pnpm-store",
            Risk::Redownload,
            1024,
            "pnpm",
            &["store", "prune"],
        ));
    }
    save_plan(&h, t0, items);
    open_plan_screen(&mut h);
    let screen = h.screen(80, 24);
    assert!(
        screen.contains("estimate)"),
        "estimate legend must not be clipped at 80 cols:\n{screen}"
    );
}

#[test]
fn no_color_and_tiny_terminals_on_plan_screen() {
    let mut h = Harness::with_theme(vec![], Theme::plain());
    let t0 = h.backend.world.clock.now();
    save_plan(
        &h,
        t0,
        vec![plan_item_native(
            "/home/u/.local/share/pnpm/store",
            Category::Node,
            "node.pnpm-store",
            Risk::Redownload,
            3072,
            "pnpm",
            &["store", "prune"],
        )],
    );
    open_plan_screen(&mut h);

    let buf = h.draw(80, 24);
    for cell in buf.content() {
        assert_eq!(cell.fg, Color::Reset, "fg of {:?}", cell.symbol());
        assert_eq!(cell.bg, Color::Reset, "bg of {:?}", cell.symbol());
    }

    for (w, ht) in [(1, 1), (20, 5), (40, 10), (80, 24), (200, 60)] {
        h.draw(w, ht);
        h.type_str("?");
        h.draw(w, ht);
        h.type_str("?");
    }
}
