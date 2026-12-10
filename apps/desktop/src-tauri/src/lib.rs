//! Thin Tauri desktop shell wiring `kitx9_sweep_engine` and `kitx9_sweep_platform`
//! into the desktop window.

mod chrome;
#[cfg(test)]
mod command_names;
mod commands;
mod consumer;
mod fda;
mod inside;
mod lang;
mod project_roots;
mod reveal;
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
    let settings = lang::DesktopSettings::load(&engine.state_dir());
    let (resolved_lang, source) = lang::resolve(&kitx9_sweep_platform::load_config(), &settings);
    let shared_lang = lang::SharedLang::new(resolved_lang);
    tracing::info!(lang = %resolved_lang, source = %source.code(), "starting desktop app");

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let tray_refresher = tray::setup(app.handle(), engine.clone(), shared_lang.clone())?;
            app.manage(
                commands::AppState::new(engine, shared_lang, tray_refresher)
                    .with_lang_source(source),
            );
            app.manage(chrome::setup(app));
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
            commands::set_language,
            commands::get_home_dir,
            commands::scan,
            commands::scan_stream,
            commands::scan_cancel,
            commands::last_scan,
            commands::disk_space,
            commands::clean_selected,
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
            commands::doctor,
            commands::overview,
            commands::get_settings,
            commands::set_settings,
            commands::detected_project_folders,
            commands::get_policy,
            commands::propose_policy,
            commands::set_policy,
            commands::policy_gaps,
            commands::turn_off_policy,
            commands::window_look,
            commands::full_disk_access,
            commands::open_full_disk_access_settings,
            commands::path_exists,
            commands::reveal_path,
            commands::largest_inside,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use crate::command_names::COMMANDS;

    fn extract_generate_handler_commands(source: &str) -> Vec<String> {
        let marker = "tauri::generate_handler![";
        let start = source
            .find(marker)
            .expect("lib.rs must contain tauri::generate_handler![")
            + marker.len();
        let rest = &source[start..];
        let end = rest
            .find(']')
            .expect("tauri::generate_handler![ must be closed with ]");
        rest[..end]
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|entry| {
                entry
                    .strip_prefix("commands::")
                    .unwrap_or_else(|| panic!("expected commands::<name>, got `{entry}`"))
                    .to_owned()
            })
            .collect()
    }

    #[test]
    fn command_lists_match_across_handler_build_and_capabilities() {
        let expected: BTreeSet<String> = COMMANDS.iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(
            expected.len(),
            COMMANDS.len(),
            "duplicate entries in command_names::COMMANDS"
        );

        let build_rs = include_str!("../build.rs");
        assert!(
            build_rs.contains("include!(\"src/command_names.rs\")"),
            "build.rs must include src/command_names.rs as its command list"
        );

        let handler_list = extract_generate_handler_commands(include_str!("lib.rs"));
        let handler_set: BTreeSet<String> = handler_list.iter().cloned().collect();
        assert_eq!(
            handler_set.len(),
            handler_list.len(),
            "duplicate entries in tauri::generate_handler!"
        );
        assert_eq!(
            handler_set, expected,
            "lib.rs generate_handler! commands differ from command_names::COMMANDS"
        );

        let cap_json: serde_json::Value =
            serde_json::from_str(include_str!("../capabilities/default.json"))
                .expect("capabilities/default.json must be valid JSON");
        let permissions = cap_json["permissions"]
            .as_array()
            .expect("capabilities/default.json must have a permissions array");

        let mut cap_list = Vec::new();
        for perm in permissions {
            let perm = perm.as_str().expect("permission entry must be a string");
            assert_ne!(
                perm, "core:default",
                "capabilities/default.json must not grant broad core:default"
            );
            if let Some(cmd) = perm.strip_prefix("allow-") {
                cap_list.push(cmd.replace('-', "_"));
            }
        }
        let cap_set: BTreeSet<String> = cap_list.iter().cloned().collect();
        assert_eq!(
            cap_set.len(),
            cap_list.len(),
            "duplicate allow-* entries in capabilities/default.json"
        );
        assert_eq!(
            cap_set, expected,
            "capabilities/default.json allow-* commands differ from command_names::COMMANDS"
        );
    }
}
