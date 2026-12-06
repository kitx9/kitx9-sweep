//! Thin Tauri desktop shell wiring `kitx9_sweep_engine` and `kitx9_sweep_platform`
//! into the desktop window.

mod commands;
mod lang;
mod tray;

use tauri::Manager;

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();
    // Release uses panic=abort: log the panic through tracing before aborting.
    std::panic::set_hook(Box::new(|info| tracing::error!("panic: {info}")));

    let engine = kitx9_sweep_platform::engine().expect("failed to initialize sweep engine");
    let (resolved_lang, source) = lang::resolve();
    tracing::info!(lang = %resolved_lang, source = %source.code(), "starting desktop app");

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(move |app| {
            let tray_refresher = tray::setup(app.handle(), engine.clone(), resolved_lang)?;
            app.manage(commands::AppState::new(
                engine,
                resolved_lang,
                tray_refresher,
            ));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_language,
            commands::get_home_dir,
            commands::scan,
            commands::explain,
            commands::create_plan,
            commands::list_plans,
            commands::get_plan,
            commands::approve,
            commands::approval_status,
            commands::apply,
            commands::runs,
            commands::undo,
            commands::purge,
            commands::run_detail,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
