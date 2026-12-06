// Single source of truth for every #[tauri::command] exposed by the desktop app.
// Included by build.rs (for tauri_build AppManifest) and lib.rs (for tests
// verifying generate_handler! and capabilities/default.json match).
pub const COMMANDS: &[&str] = &[
    "get_language",
    "set_language",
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
    "doctor",
    "overview",
    "get_policy",
    "propose_policy",
    "set_policy",
    "policy_gaps",
    "turn_off_policy",
    "window_look",
];
