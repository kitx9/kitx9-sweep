//! System tray (menu bar) icon, menu model, periodic refresh and notifications.

use std::collections::HashSet;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::time::Duration;

use kitx9_sweep_core::i18n::{format as i18n_format, text};
use kitx9_sweep_core::{Lang, Os, PlanHash};
use kitx9_sweep_engine::Engine;

use crate::lang::SharedLang;
use kitx9_sweep_engine::usecases::plan::{PlanStatus, PlanSummary};
use kitx9_sweep_engine::usecases::runs::RunSummary;
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Runtime, Theme, WindowEvent};
use tauri_plugin_notification::NotificationExt;

/// Identifier of the single tray icon owned by the desktop app.
pub const TRAY_ID: &str = "kitx9-sweep-tray";

/// Event emitted to the main window when a tray item asks to navigate.
pub const NAVIGATE_EVENT: &str = "tray:navigate";

/// Maximum number of individual pending plans listed directly in the tray menu.
pub const MAX_TRAY_PLANS: usize = 5;

/// How often the background thread polls the engine for new pending plans.
pub const REFRESH_INTERVAL: Duration = Duration::from_secs(30);

const ID_PENDING: &str = "tray.pending";
const ID_PLAN_PREFIX: &str = "tray.plan:";
const ID_LAST_RUN: &str = "tray.last_run";
const ID_OPEN: &str = "tray.open";
const ID_QUIT: &str = "tray.quit";

const ICON_MACOS_TEMPLATE: &[u8] = include_bytes!("../icons/tray-template.png");
/// Dark glyph for light trays (Windows and Linux).
const ICON_FOR_LIGHT: &[u8] = include_bytes!("../icons/tray-light.png");
/// Light glyph for dark trays (Windows and Linux).
const ICON_FOR_DARK: &[u8] = include_bytes!("../icons/tray-dark.png");

/// Picks the tray image for the platform and the system theme. macOS gets the
/// template image (the system tints it); other systems get the glyph that
/// contrasts with the theme, the light glyph when the theme is unknown.
pub fn tray_icon_bytes(os: Os, theme: Option<Theme>) -> &'static [u8] {
    match (os, theme) {
        (Os::Macos, _) => ICON_MACOS_TEMPLATE,
        (_, Some(Theme::Light)) => ICON_FOR_LIGHT,
        _ => ICON_FOR_DARK,
    }
}

/// Payload sent with [`NAVIGATE_EVENT`] to route the frontend window.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct NavigatePayload {
    pub route: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
}

/// One pending plan row in the tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayPlanEntry {
    pub plan_hash: String,
    pub short_hash: String,
    pub bytes_reclaimable: u64,
    pub label: String,
}

/// Pure, testable representation of the tray menu contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayModel {
    pub pending_count: usize,
    pub pending_label: String,
    pub pending_plans: Vec<TrayPlanEntry>,
    pub last_run_label: String,
    pub open_label: String,
    pub quit_label: String,
}

/// Tracks which pending plans have already triggered a notification so each
/// newly appearing plan notifies at most once.
#[derive(Debug, Default)]
pub struct PendingTracker {
    initialized: bool,
    seen: HashSet<PlanHash>,
}

impl PendingTracker {
    /// Marks a plan hash as already known (for example, created in the GUI)
    /// so it does not trigger an agent-waiting notification.
    pub fn mark_seen(&mut self, hash: PlanHash) {
        self.seen.insert(hash);
    }

    /// Observes the latest plan summaries and returns pending plans that have
    /// appeared since the previous observation.
    ///
    /// The first call seeds the tracker with already-pending plans and returns
    /// an empty list so starting the app does not fire stale notifications.
    pub fn observe(&mut self, plans: &[PlanSummary]) -> Vec<PlanSummary> {
        let pending: Vec<&PlanSummary> = plans
            .iter()
            .filter(|p| p.status == PlanStatus::Pending)
            .collect();
        if !self.initialized {
            self.initialized = true;
            for p in pending {
                self.seen.insert(p.plan_hash.clone());
            }
            return Vec::new();
        }
        let mut newly_seen = Vec::new();
        for p in pending {
            if self.seen.insert(p.plan_hash.clone()) {
                newly_seen.push(p.clone());
            }
        }
        newly_seen
    }
}

/// Builds a localized [`TrayModel`] from plan and run summaries.
pub fn build_model(plans: &[PlanSummary], runs: &[RunSummary], lang: Lang) -> TrayModel {
    let pending: Vec<&PlanSummary> = plans
        .iter()
        .filter(|p| p.status == PlanStatus::Pending)
        .collect();
    let pending_count = pending.len();

    let pending_label = match pending_count {
        0 => text(lang, "tray.pending_none"),
        1 => text(lang, "tray.pending_one"),
        n => {
            let count = n.to_string();
            i18n_format(lang, "tray.pending_many", &[("count", &count)])
        }
    };

    let pending_plans = pending
        .into_iter()
        .take(MAX_TRAY_PLANS)
        .map(|p| {
            let short = p.plan_hash.short();
            let size = kitx9_sweep_core::display::size(p.bytes_reclaimable);
            let label = i18n_format(lang, "tray.plan_item", &[("hash", &short), ("size", &size)]);
            TrayPlanEntry {
                plan_hash: p.plan_hash.as_str().to_owned(),
                short_hash: short,
                bytes_reclaimable: p.bytes_reclaimable,
                label,
            }
        })
        .collect();

    let last_run_label = match runs.first() {
        Some(run) => {
            let freed = kitx9_sweep_core::display::size(run.freed);
            let pending_trash = kitx9_sweep_core::display::size(run.pending_trash);
            i18n_format(
                lang,
                "tray.last_run",
                &[("freed", &freed), ("pending", &pending_trash)],
            )
        }
        None => text(lang, "tray.last_run_none"),
    };

    TrayModel {
        pending_count,
        pending_label,
        pending_plans,
        last_run_label,
        open_label: text(lang, "tray.open"),
        quit_label: text(lang, "tray.quit"),
    }
}

/// Formats the localized title and body for a new pending plan notification.
pub fn format_notification(plan: &PlanSummary, lang: Lang) -> (String, String) {
    let short = plan.plan_hash.short();
    let size = kitx9_sweep_core::display::size(plan.bytes_reclaimable);
    let title = text(lang, "tray.notify_title");
    let body = i18n_format(
        lang,
        "tray.notify_body",
        &[("hash", &short), ("size", &size)],
    );
    (title, body)
}

#[derive(Debug)]
enum TraySignal {
    Refresh,
    MarkSeen(PlanHash),
}

/// Handle stored in [`crate::commands::AppState`] so commands can trigger an
/// immediate tray refresh when the user creates, approves, applies, undoes or
/// purges from the window.
#[derive(Debug, Clone, Default)]
pub struct TrayRefresher {
    tx: Option<Sender<TraySignal>>,
}

impl TrayRefresher {
    pub fn refresh(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(TraySignal::Refresh);
        }
    }

    pub fn mark_seen(&self, hash: PlanHash) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(TraySignal::MarkSeen(hash));
        }
    }
}

fn build_tauri_menu<R: Runtime>(app: &AppHandle<R>, model: &TrayModel) -> tauri::Result<Menu<R>> {
    let menu = Menu::new(app)?;

    let pending_item = MenuItem::with_id(
        app,
        ID_PENDING,
        &model.pending_label,
        model.pending_count > 0,
        None::<&str>,
    )?;
    menu.append(&pending_item)?;

    for entry in &model.pending_plans {
        let id = format!("{ID_PLAN_PREFIX}{}", entry.plan_hash);
        let item = MenuItem::with_id(app, id, &entry.label, true, None::<&str>)?;
        menu.append(&item)?;
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let last_run_item =
        MenuItem::with_id(app, ID_LAST_RUN, &model.last_run_label, false, None::<&str>)?;
    menu.append(&last_run_item)?;

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let open_item = MenuItem::with_id(app, ID_OPEN, &model.open_label, true, None::<&str>)?;
    menu.append(&open_item)?;

    let quit_item = MenuItem::with_id(app, ID_QUIT, &model.quit_label, true, None::<&str>)?;
    menu.append(&quit_item)?;

    Ok(menu)
}

/// Shows and focuses the main application window.
pub fn show_main_window<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Shows the main window and asks the frontend router to open the Approve view.
pub fn open_approve_page<R: Runtime>(app: &AppHandle<R>, hash: Option<String>) {
    show_main_window(app);
    let payload = NavigatePayload {
        route: "/advanced/approve",
        hash,
    };
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.emit(NAVIGATE_EVENT, payload);
    } else {
        let _ = app.emit(NAVIGATE_EVENT, payload);
    }
}

fn handle_menu_click<R: Runtime>(app: &AppHandle<R>, id: &str) {
    if id == ID_OPEN {
        show_main_window(app);
    } else if id == ID_QUIT {
        app.exit(0);
    } else if id == ID_PENDING {
        open_approve_page(app, None);
    } else if let Some(hash) = id.strip_prefix(ID_PLAN_PREFIX) {
        open_approve_page(app, Some(hash.to_owned()));
    }
}

fn update_tray_menu<R: Runtime>(app: &AppHandle<R>, model: TrayModel, tooltip: String) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(tray) = app_handle.tray_by_id(TRAY_ID) else {
            return;
        };
        let _ = tray.set_tooltip(Some(tooltip));
        match build_tauri_menu(&app_handle, &model) {
            Ok(menu) => {
                if let Err(err) = tray.set_menu(Some(menu)) {
                    tracing::warn!(error = %err, "failed to update tray menu");
                }
            }
            Err(err) => tracing::warn!(error = %err, "failed to build tray menu"),
        }
    });
}

fn set_tray_icon<R: Runtime>(app: &AppHandle<R>, bytes: &'static [u8]) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match Image::from_bytes(bytes) {
        Ok(icon) => {
            if let Err(err) = tray.set_icon(Some(icon)) {
                tracing::warn!(error = %err, "failed to update tray icon");
            }
        }
        Err(err) => tracing::warn!(error = %err, "failed to decode tray icon"),
    }
}

fn send_notifications<R: Runtime>(app: &AppHandle<R>, new_plans: &[PlanSummary], lang: Lang) {
    for plan in new_plans {
        let (title, body) = format_notification(plan, lang);
        // Skip silently if native notifications are unavailable on this platform.
        if let Err(err) = app.notification().builder().title(title).body(body).show() {
            tracing::debug!(error = %err, "native notification unavailable; skipping");
        }
    }
}

fn poll_once<R: Runtime>(
    app: &AppHandle<R>,
    engine: &Engine,
    shared_lang: &SharedLang,
    tracker: &mut PendingTracker,
) {
    // Read per poll, so a language switch applies to the next menu build.
    let lang = shared_lang.get();
    let plans = engine.list_plans().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "tray refresh failed to list plans");
        Vec::new()
    });
    let runs = engine.list_runs().unwrap_or_else(|err| {
        tracing::warn!(error = %err, "tray refresh failed to list runs");
        Vec::new()
    });

    let newly_pending = tracker.observe(&plans);
    let model = build_model(&plans, &runs, lang);
    update_tray_menu(app, model, text(lang, "tray.tooltip"));
    if !newly_pending.is_empty() {
        send_notifications(app, &newly_pending, lang);
    }
}

/// Initializes the system tray icon and spawns the background refresher thread.
pub fn setup<R: Runtime>(
    app: &AppHandle<R>,
    engine: Engine,
    shared_lang: SharedLang,
) -> tauri::Result<TrayRefresher> {
    let lang = shared_lang.get();
    let os = engine.os();
    let is_macos = os == Os::Macos;
    let main_window = app.get_webview_window("main");
    let theme = main_window.as_ref().and_then(|w| w.theme().ok());
    let icon = Image::from_bytes(tray_icon_bytes(os, theme))?;

    let initial_model = build_model(&[], &[], lang);
    let initial_menu = build_tauri_menu(app, &initial_model)?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .icon_as_template(is_macos)
        .tooltip(text(lang, "tray.tooltip"))
        .menu(&initial_menu)
        .show_menu_on_left_click(true)
        .on_menu_event(|app, event| {
            handle_menu_click(app, event.id().as_ref());
        })
        .build(app)?;

    // Keep the tray glyph readable when the system switches light and dark.
    if let (false, Some(window)) = (is_macos, main_window) {
        let app_handle = app.clone();
        window.on_window_event(move |event| {
            if let WindowEvent::ThemeChanged(theme) = event {
                set_tray_icon(&app_handle, tray_icon_bytes(os, Some(*theme)));
            }
        });
    }

    let (tx, rx) = mpsc::channel::<TraySignal>();
    let app_handle = app.clone();
    std::thread::Builder::new()
        .name("tray-refresh".to_owned())
        .spawn(move || {
            let mut tracker = PendingTracker::default();
            poll_once(&app_handle, &engine, &shared_lang, &mut tracker);

            loop {
                match rx.recv_timeout(REFRESH_INTERVAL) {
                    Ok(signal) => {
                        let mut should_refresh = matches!(signal, TraySignal::Refresh);
                        if let TraySignal::MarkSeen(hash) = signal {
                            tracker.mark_seen(hash);
                        }
                        // Drain any queued signals so bursts coalesce into one poll.
                        while let Ok(next) = rx.try_recv() {
                            match next {
                                TraySignal::Refresh => should_refresh = true,
                                TraySignal::MarkSeen(hash) => tracker.mark_seen(hash),
                            }
                        }
                        if should_refresh {
                            poll_once(&app_handle, &engine, &shared_lang, &mut tracker);
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        poll_once(&app_handle, &engine, &shared_lang, &mut tracker);
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .map_err(tauri::Error::Io)?;

    Ok(TrayRefresher { tx: Some(tx) })
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::{ApprovedBy, PlanHash, RunId, RunStatus, Timestamp};

    use super::*;

    fn fake_plan(hash: &str, bytes: u64, status: PlanStatus) -> PlanSummary {
        PlanSummary {
            plan_hash: PlanHash(hash.to_owned()),
            created_at: Timestamp(1_700_000_000_000),
            expires_at: Timestamp(1_700_086_400_000),
            items: 2,
            bytes_reclaimable: bytes,
            estimate: false,
            status,
        }
    }

    fn fake_run(id: &str, freed: u64, pending_trash: u64) -> RunSummary {
        RunSummary {
            id: RunId(id.to_owned()),
            started_at: Timestamp(1_700_000_000_000),
            finished_at: Some(Timestamp(1_700_000_005_000)),
            plan_hash: PlanHash("a".repeat(64)),
            approved_by: Some(ApprovedBy::Gui),
            approval_method: None,
            items: 3,
            freed,
            pending_trash,
            status: RunStatus::Completed,
            undone: false,
        }
    }

    #[test]
    fn model_with_no_plans_or_runs_en_and_vi() {
        let en = build_model(&[], &[], Lang::En);
        assert_eq!(en.pending_count, 0);
        assert_eq!(en.pending_label, "No plans waiting for approval");
        assert!(en.pending_plans.is_empty());
        assert_eq!(en.last_run_label, "Last run: none");
        assert_eq!(en.open_label, "Open kitx9-sweep");
        assert_eq!(en.quit_label, "Quit");

        let vi = build_model(&[], &[], Lang::Vi);
        assert_eq!(vi.pending_count, 0);
        assert_eq!(vi.pending_label, text(Lang::Vi, "tray.pending_none"));
        assert_eq!(vi.last_run_label, text(Lang::Vi, "tray.last_run_none"));
        assert_eq!(vi.open_label, text(Lang::Vi, "tray.open"));
        assert_eq!(vi.quit_label, text(Lang::Vi, "tray.quit"));
    }

    #[test]
    fn model_counts_only_pending_and_caps_at_five() {
        let mut plans = Vec::new();
        for i in 0..7 {
            plans.push(fake_plan(
                &format!("{i:064x}"),
                (i as u64 + 1) * 1024 * 1024,
                PlanStatus::Pending,
            ));
        }
        plans.push(fake_plan(
            &"a".repeat(64),
            4096,
            PlanStatus::Approved(kitx9_sweep_core::Approval::new(
                PlanHash("a".repeat(64)),
                kitx9_sweep_core::ApprovedBy::Gui,
                Timestamp::from_unix_ms(0),
                Timestamp::from_unix_ms(1),
            )),
        ));
        plans.push(fake_plan(
            &"b".repeat(64),
            4096,
            PlanStatus::Applied(RunId("run-1".into())),
        ));
        plans.push(fake_plan(&"c".repeat(64), 4096, PlanStatus::Expired));

        let runs = vec![fake_run("run-2", 2 * 1024 * 1024, 512 * 1024)];
        let model = build_model(&plans, &runs, Lang::En);

        assert_eq!(model.pending_count, 7);
        assert_eq!(model.pending_label, "7 plans waiting for approval");
        assert_eq!(model.pending_plans.len(), MAX_TRAY_PLANS);
        assert_eq!(
            model.pending_plans[0].short_hash,
            format!("{:064x}", 0)[..12]
        );
        assert_eq!(
            model.pending_plans[0].label,
            format!("{}  (1.0 MiB)", &format!("{:064x}", 0)[..12])
        );
        assert_eq!(
            model.last_run_label,
            "Last run: 2.0 MiB freed, 512.0 KiB in trash"
        );
    }

    #[test]
    fn model_uses_singular_label_for_one_pending_plan() {
        let plans = vec![fake_plan(
            "abcdef0123456789abcdef0123456789",
            512,
            PlanStatus::Pending,
        )];
        let model = build_model(&plans, &[], Lang::En);
        assert_eq!(model.pending_count, 1);
        assert_eq!(model.pending_label, "1 plan waiting for approval");
        assert_eq!(model.pending_plans.len(), 1);
        assert_eq!(model.pending_plans[0].short_hash, "abcdef012345");
        assert_eq!(model.pending_plans[0].label, "abcdef012345  (512 B)");
    }

    #[test]
    fn tracker_notifies_once_per_newly_appearing_pending_plan() {
        let mut tracker = PendingTracker::default();
        let initial = fake_plan(&"1".repeat(64), 1024, PlanStatus::Pending);
        let agent_plan = fake_plan(&"2".repeat(64), 2048, PlanStatus::Pending);
        let gui_plan = fake_plan(&"3".repeat(64), 4096, PlanStatus::Pending);
        let expired = fake_plan(&"4".repeat(64), 8192, PlanStatus::Expired);

        // First observation seeds already-pending plans without notifying.
        assert!(tracker.observe(std::slice::from_ref(&initial)).is_empty());

        // GUI-created plan marked seen does not notify.
        tracker.mark_seen(gui_plan.plan_hash.clone());

        // Second observation: only the new agent plan triggers a notification.
        let newly = tracker.observe(&[
            initial.clone(),
            agent_plan.clone(),
            gui_plan.clone(),
            expired,
        ]);
        assert_eq!(newly.len(), 1);
        assert_eq!(newly[0].plan_hash, agent_plan.plan_hash);

        // Third observation with the same plan does not notify again.
        assert!(tracker.observe(&[initial, agent_plan, gui_plan]).is_empty());
    }

    #[test]
    fn notification_text_is_localized() {
        let plan = fake_plan("deadbeef12345678", 4096, PlanStatus::Pending);
        let (title_en, body_en) = format_notification(&plan, Lang::En);
        assert_eq!(title_en, "kitx9-sweep");
        assert!(body_en.contains("An agent is waiting for approval"));
        assert!(body_en.contains("deadbeef1234"));
        assert!(body_en.contains("4.0 KiB"));

        let (title_vi, body_vi) = format_notification(&plan, Lang::Vi);
        assert_eq!(title_vi, "kitx9-sweep");
        assert!(body_vi.contains("deadbeef1234"));
        assert!(body_vi.contains("4.0 KiB"));
        assert_ne!(body_vi, body_en);
    }

    #[test]
    fn model_reflects_engine_plan_and_run_lifecycle() {
        use kitx9_sweep_core::Approval;
        use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortResult};
        use kitx9_sweep_engine::testing::FakeWorld;
        use kitx9_sweep_engine::usecases::plan::PlanRequest;
        use kitx9_sweep_engine::usecases::scan::ScanRequest;
        use kitx9_sweep_rules::{PathVars, RuleSet, Var};

        struct AlwaysApprove;
        impl Approver for AlwaysApprove {
            fn request(
                &self,
                plan: &kitx9_sweep_core::Plan,
                now: Timestamp,
            ) -> PortResult<ApprovalDecision> {
                Ok(ApprovalDecision::Approved(Approval::new(
                    plan.plan_hash.clone(),
                    ApprovedBy::Gui,
                    now,
                    plan.expires_at,
                )))
            }
        }

        let rules = RuleSet::from_sources([(
            "test.toml",
            r#"
[[rule]]
id = "go.build-cache"
category = "go"
risk = "regenerable"
scope = "global"
reason_key = "rule.go.build-cache.reason"
cost_key = "rule.go.build-cache.cost"
paths.macos = ["{cache}/go-build"]
paths.linux = ["{cache}/go-build"]
paths.windows = ["{cache}/go-build"]
"#,
        )])
        .expect("valid rules");
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp");
        let world = FakeWorld::with(vars, rules);
        world.fs.add_dir("/home/u/.cache/go-build");
        world.fs.add_file("/home/u/.cache/go-build/a.obj", 4096);
        let engine = world.engine.clone();

        engine.scan_and_save(&ScanRequest::default()).unwrap();
        let outcome = engine.plan(&PlanRequest::default()).unwrap();
        assert!(outcome.saved);

        let before = build_model(
            &engine.list_plans().unwrap(),
            &engine.list_runs().unwrap(),
            Lang::En,
        );
        assert_eq!(before.pending_count, 1);
        assert_eq!(before.pending_label, "1 plan waiting for approval");
        assert_eq!(before.pending_plans.len(), 1);
        assert_eq!(
            before.pending_plans[0].plan_hash,
            outcome.plan.plan_hash.as_str()
        );
        assert!(before.pending_plans[0].label.contains("4.0 KiB"));
        assert_eq!(before.last_run_label, "Last run: none");

        engine
            .approve(&outcome.plan.plan_hash, &AlwaysApprove)
            .unwrap();
        engine.apply(&outcome.plan.plan_hash).unwrap();

        let after = build_model(
            &engine.list_plans().unwrap(),
            &engine.list_runs().unwrap(),
            Lang::En,
        );
        assert_eq!(after.pending_count, 0);
        assert_eq!(after.pending_label, "No plans waiting for approval");
        assert!(after.pending_plans.is_empty());
        assert_eq!(
            after.last_run_label,
            "Last run: 0 B freed, 4.0 KiB in trash"
        );
    }

    #[test]
    fn tray_icon_follows_platform_and_theme() {
        // The three images are different files, so comparing bytes is exact.
        assert!(tray_icon_bytes(Os::Macos, Some(Theme::Light)) == ICON_MACOS_TEMPLATE);
        assert!(tray_icon_bytes(Os::Windows, Some(Theme::Light)) == ICON_FOR_LIGHT);
        assert!(tray_icon_bytes(Os::Linux, Some(Theme::Dark)) == ICON_FOR_DARK);
        assert!(tray_icon_bytes(Os::Windows, None) == ICON_FOR_DARK);
        for bytes in [ICON_MACOS_TEMPLATE, ICON_FOR_LIGHT, ICON_FOR_DARK] {
            assert!(Image::from_bytes(bytes).is_ok());
        }
    }
}
