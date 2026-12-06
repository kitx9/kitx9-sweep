//! Snapshot and key-handling tests for the foundation and the Scan screen.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::style::Color;

use super::app::Screen;
use super::testing::{Call, Harness, assert_snapshot, item, sample_items};
use super::theme::Theme;
use kitx9_sweep_core::{Category, ItemId, Risk};

fn rows_text(h: &Harness) -> String {
    h.screen(80, 24)
}

// ----- snapshots -----

#[test]
fn snapshot_empty_state() {
    let h = Harness::new(vec![]);
    assert_snapshot("scan_empty", &h.screen(80, 24));
}

#[test]
fn snapshot_scan_with_groups() {
    let h = Harness::new(sample_items());
    assert_snapshot("scan_groups_80x24", &h.screen(80, 24));
    assert_snapshot("scan_groups_120x30", &h.screen(120, 30));
}

#[test]
fn snapshot_filter_active() {
    let mut h = Harness::new(sample_items());
    h.type_str("/");
    h.type_str("npm");
    assert_snapshot("scan_filter_typing", &h.screen(80, 24));
    h.press(KeyCode::Enter);
    assert_snapshot("scan_filter_applied", &h.screen(80, 24));
}

#[test]
fn snapshot_explain_panel() {
    let mut h = Harness::new(sample_items());
    h.press(KeyCode::Down); // first item of the first group
    h.type_str("e");
    assert_snapshot("scan_explain", &h.screen(80, 24));
}

#[test]
fn snapshot_help_overlay() {
    let mut h = Harness::new(sample_items());
    h.type_str("?");
    assert_snapshot("help_overlay", &h.screen(80, 24));
}

#[test]
fn no_color_renders_without_any_color() {
    let mut h = Harness::with_theme(sample_items(), Theme::plain());
    for check in [false, true] {
        if check {
            h.type_str("e");
        }
        let buf = h.draw(80, 24);
        for cell in buf.content() {
            assert_eq!(cell.fg, Color::Reset, "fg of {:?}", cell.symbol());
            assert_eq!(cell.bg, Color::Reset, "bg of {:?}", cell.symbol());
        }
    }
    assert_snapshot("scan_no_color", &h.screen(80, 24));
}

#[test]
fn color_theme_does_use_color() {
    let h = Harness::new(sample_items());
    assert!(
        h.draw(80, 24)
            .content()
            .iter()
            .any(|c| c.fg != Color::Reset)
    );
}

#[test]
fn fits_tiny_terminals_without_panicking() {
    let mut h = Harness::new(sample_items());
    for (w, ht) in [(1, 1), (20, 5), (40, 10), (80, 24), (200, 60)] {
        h.draw(w, ht);
        h.type_str("e");
        h.draw(w, ht);
        h.press(KeyCode::Esc);
        h.type_str("?");
        h.draw(w, ht);
        h.type_str("?");
    }
}

// ----- selection and keys -----

fn selected_paths(h: &Harness) -> Vec<String> {
    h.app
        .screens
        .scan
        .selected_for_test()
        .into_iter()
        .map(|i| i.path)
        .collect()
}

#[test]
fn preselects_safe_items_only() {
    let h = Harness::new(sample_items());
    assert_eq!(
        selected_paths(&h),
        [
            "/home/u/.npm/_cacache",
            "/home/u/.local/share/pnpm/store",
            "/home/u/.cargo/registry"
        ]
    );
    let text = rows_text(&h);
    assert!(!text.contains(".ssh"), "protected items never appear");
    assert!(text.contains("old.iso"), "user_data is listed");
}

#[test]
fn space_toggles_an_item_and_locked_items_stay_off() {
    let mut h = Harness::new(sample_items());
    // Rows: Node group, npm, pnpm, Rust group, cargo, Browsers group, held, Downloads group, iso
    // (groups sort by category order).
    h.press(KeyCode::Down);
    h.press(KeyCode::Char(' '));
    assert!(!selected_paths(&h).contains(&"/home/u/.npm/_cacache".to_owned()));
    h.press(KeyCode::Char(' '));
    assert!(selected_paths(&h).contains(&"/home/u/.npm/_cacache".to_owned()));

    // The held item cannot be ticked.
    h.type_str("/firefox");
    h.press(KeyCode::Enter);
    h.press(KeyCode::Down);
    h.press(KeyCode::Char(' '));
    assert!(!selected_paths(&h).iter().any(|p| p.contains("firefox")));
}

#[test]
fn user_data_can_be_ticked_by_hand() {
    let mut h = Harness::new(sample_items());
    h.type_str("/iso");
    h.press(KeyCode::Enter);
    h.press(KeyCode::Down);
    h.press(KeyCode::Char(' '));
    assert_eq!(
        selected_paths(&h).last().unwrap(),
        "/home/u/Downloads/old.iso"
    );
}

#[test]
fn a_toggles_the_whole_group() {
    let mut h = Harness::new(sample_items());
    // Cursor starts on the first group header (Node): both items are ticked.
    h.type_str("a");
    let paths = selected_paths(&h);
    assert_eq!(paths, ["/home/u/.cargo/registry"], "Node group cleared");
    h.type_str("a");
    assert_eq!(selected_paths(&h).len(), 3, "Node group ticked again");
    // From an item row, `a` acts on that item's group.
    h.press(KeyCode::Down);
    h.type_str("a");
    assert_eq!(selected_paths(&h), ["/home/u/.cargo/registry"]);
}

#[test]
fn enter_folds_a_group() {
    let mut h = Harness::new(sample_items());
    assert!(rows_text(&h).contains(".npm"));
    h.press(KeyCode::Enter);
    let folded = rows_text(&h);
    assert!(!folded.contains(".npm"), "{folded}");
    assert_eq!(selected_paths(&h).len(), 3, "folding keeps the selection");
    h.press(KeyCode::Enter);
    assert!(rows_text(&h).contains(".npm"));
}

#[test]
fn filter_narrows_rows_and_esc_clears_it() {
    let mut h = Harness::new(sample_items());
    h.type_str("/cargo");
    let typing = rows_text(&h);
    assert!(
        typing.contains("cargo") && !typing.contains(".npm"),
        "{typing}"
    );
    h.press(KeyCode::Enter);
    h.press(KeyCode::Esc);
    assert!(!h.app.should_quit, "Esc clears the filter before quitting");
    assert!(rows_text(&h).contains(".npm"));
    h.press(KeyCode::Esc);
    assert!(h.app.should_quit);
}

#[test]
fn typing_in_the_filter_does_not_trigger_keys() {
    let mut h = Harness::new(sample_items());
    h.type_str("/q4p?");
    assert!(!h.app.should_quit && !h.app.help_open);
    assert_eq!(h.app.active, Screen::Scan);
}

#[test]
fn p_plans_exactly_the_selection() {
    let mut h = Harness::new(sample_items());
    h.type_str("p");
    let calls = h.backend.calls();
    let Some(ids) = calls.iter().rev().find_map(|c| match c {
        Call::Plan(ids) => Some(ids),
        _ => None,
    }) else {
        panic!("no plan call: {calls:?}");
    };
    let want = [
        "/home/u/.npm/_cacache",
        "/home/u/.local/share/pnpm/store",
        "/home/u/.cargo/registry",
    ];
    let want: Vec<ItemId> = want.iter().map(|p| ItemId::from_path(p)).collect();
    assert_eq!(ids, &want);
    assert_eq!(h.app.active, Screen::Plan);
    let hash = h.app.plan_hash.clone().expect("plan hash stored");
    assert_eq!(hash.as_str().len(), 64);
    assert!(h.screen(80, 24).contains(&hash.as_str()[..12]));
}

#[test]
fn p_with_user_data_ticked_plans_it_too() {
    let mut h = Harness::new(sample_items());
    h.type_str("/iso");
    h.press(KeyCode::Enter);
    h.press(KeyCode::Down);
    h.press(KeyCode::Char(' '));
    h.press(KeyCode::Esc); // clear the filter
    h.type_str("p");
    let calls = h.backend.calls();
    let Some(ids) = calls.iter().rev().find_map(|c| match c {
        Call::Plan(ids) => Some(ids),
        _ => None,
    }) else {
        panic!("no plan call: {calls:?}");
    };
    assert!(ids.contains(&ItemId::from_path("/home/u/Downloads/old.iso")));
    assert_eq!(h.app.active, Screen::Plan);
}

#[test]
fn p_with_nothing_selected_stays_and_calls_nothing() {
    let mut h = Harness::new(vec![item(
        "/home/u/Downloads/a.iso",
        Category::Downloads,
        "node.npm-cache",
        Risk::UserData,
        10,
    )]);
    h.type_str("p");
    assert_eq!(h.app.active, Screen::Scan);
    assert!(h.app.plan_hash.is_none());
    assert!(!h.backend.calls().iter().any(|c| matches!(c, Call::Plan(_))));
    assert!(h.screen(80, 24).contains("Tick at least one"));
}

#[test]
fn e_explains_the_item_under_the_cursor() {
    let mut h = Harness::new(sample_items());
    h.type_str("e");
    assert!(
        !h.backend
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Explain(_))),
        "a group row has nothing to explain"
    );
    h.press(KeyCode::Down);
    h.type_str("e");
    assert!(
        h.backend
            .calls()
            .contains(&Call::Explain("/home/u/.npm/_cacache".into()))
    );
    h.press(KeyCode::Esc);
    assert!(!h.app.should_quit, "Esc closes the panel first");
}

#[test]
fn explain_popup_grows_when_lines_wrap() {
    let mut long_item = item(
        "/home/u/very/deeply/nested/workspace/directory/Library/Developer/Xcode/DerivedData/Atlas-long-project-name",
        Category::Other,
        "node.npm-cache",
        Risk::UserData,
        128,
    );
    long_item.selected = false;
    let mut h = Harness::new(vec![long_item]);
    h.press(KeyCode::Down);
    h.type_str("e");
    let screen = h.screen(80, 24);
    assert!(
        screen.contains("Press Esc to close."),
        "close hint must not be pushed out by wrapped lines:\n{screen}"
    );
}

#[test]
fn r_rescans_in_the_background() {
    let mut h = Harness::new(sample_items());
    h.type_str("r");
    h.wait_event();
    let scans = h
        .backend
        .calls()
        .iter()
        .filter(|c| **c == Call::Scan)
        .count();
    assert_eq!(scans, 2);
}

#[test]
fn scan_runs_off_the_ui_thread_and_shows_a_spinner() {
    use std::sync::mpsc;
    let backend = std::sync::Arc::new(super::testing::FakeBackend::new(vec![]));
    let (tx, rx) = mpsc::channel();
    let mut app = super::app::App::new(backend, kitx9_sweep_core::Lang::En, Theme::plain(), tx);
    app.start();
    // Before the event is delivered the screen shows the scanning state.
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(80, 24)).unwrap();
    terminal.draw(|f| app.render(f)).unwrap();
    let text = super::testing::buffer_text(terminal.backend().buffer());
    assert!(text.contains("Scanning"), "{text}");
    app.handle_event(rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap());
}

// ----- global keys -----

#[test]
fn number_keys_and_tab_switch_screens() {
    let mut h = Harness::new(sample_items());
    for (k, s) in [
        ('2', Screen::Plan),
        ('3', Screen::Approve),
        ('4', Screen::Runs),
        ('1', Screen::Scan),
    ] {
        h.press(KeyCode::Char(k));
        assert_eq!(h.app.active, s);
    }
    h.press(KeyCode::Tab);
    assert_eq!(h.app.active, Screen::Plan);
    h.press(KeyCode::BackTab);
    assert_eq!(h.app.active, Screen::Scan);
    h.press(KeyCode::BackTab);
    assert_eq!(h.app.active, Screen::Runs);
}

#[test]
fn q_esc_and_ctrl_c_quit() {
    for press in [
        KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE),
        KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
    ] {
        let mut h = Harness::new(sample_items());
        h.app.handle_key(press);
        assert!(h.app.should_quit, "{press:?}");
    }
}

#[test]
fn help_opens_and_closes() {
    let mut h = Harness::new(sample_items());
    h.type_str("?");
    assert!(h.app.help_open);
    h.press(KeyCode::Char('q'));
    assert!(!h.app.help_open && !h.app.should_quit);
}

#[test]
fn an_item_with_protected_content_cannot_be_ticked_and_shows_why() {
    let mut archives = item(
        "/Users/u/Library/Developer/Xcode/Archives",
        Category::Xcode,
        "xcode.archives",
        Risk::UserData,
        900,
    );
    archives.contains_protected = true;
    archives.selected = false;
    let mut h = Harness::new(vec![archives]);
    assert!(
        h.screen(120, 30).contains("protected files"),
        "reason is shown"
    );
    // Group header, then the item: ticking by hand and by group does nothing.
    h.press(KeyCode::Down);
    h.press(KeyCode::Char(' '));
    h.type_str("a");
    assert!(selected_paths(&h).is_empty());
}

#[test]
fn an_item_the_engine_would_drop_is_locked_so_p_plans_every_tick() {
    // The engine never plans an item that contains another scanned item;
    // the scan selected it, but the screen must not let it be ticked.
    let outer = item(
        "/home/u/.cache/outer",
        Category::Node,
        "node.npm-cache",
        Risk::Regenerable,
        900,
    );
    let inner = item(
        "/home/u/.cache/outer/inner",
        Category::Node,
        "node.npm-cache",
        Risk::Regenerable,
        100,
    );
    let mut h = Harness::new(vec![outer, inner]);
    assert_eq!(selected_paths(&h), ["/home/u/.cache/outer/inner"]);
    assert!(
        h.screen(120, 30).contains("It contains scanned items"),
        "the engine's reason is shown"
    );
    h.type_str("a");
    h.type_str("a");
    assert_eq!(selected_paths(&h), ["/home/u/.cache/outer/inner"]);
    h.type_str("p");
    let plan = h
        .backend
        .world
        .engine
        .load_plan(h.app.plan_hash.as_ref().expect("planned"))
        .unwrap();
    let planned: Vec<&str> = plan.items.iter().map(|p| p.item.path.as_str()).collect();
    assert_eq!(planned, ["/home/u/.cache/outer/inner"]);
}
