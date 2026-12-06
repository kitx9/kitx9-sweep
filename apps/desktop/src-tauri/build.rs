// Every #[tauri::command] is listed here and granted in capabilities/default.json
// as `allow-<name-with-dashes>`.
const COMMANDS: &[&str] = &[
    "get_language",
    "get_home_dir",
    "scan",
    "explain",
    "create_plan",
    "list_plans",
    "get_plan",
    "approve",
    "approval_status",
    "apply",
    "runs",
    "undo",
    "purge",
    "run_detail",
];

fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri build");
}
