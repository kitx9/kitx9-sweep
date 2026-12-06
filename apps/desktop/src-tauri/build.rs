// Every #[tauri::command] is declared once in src/command_names.rs and granted
// in capabilities/default.json as `allow-<name-with-dashes>`.
include!("src/command_names.rs");

fn main() {
    println!("cargo:rerun-if-changed=src/command_names.rs");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri build");
}
