//! The window's native chrome, per OS.
//!
//! * macOS: the window, title bar overlay, traffic lights and sidebar
//!   vibrancy come from `tauri.macos.conf.json`; nothing to do at run time.
//! * Windows: the window is transparent (`tauri.windows.conf.json`); Mica is
//!   applied here and only exists on Windows 11. On Windows 10 it fails and
//!   the UI paints every surface opaque.
//! * Linux and the rest: a plain opaque window.
//!
//! The UI reads the result through the `window_look` command and writes it to
//! `<html data-os="..." data-translucent>`.

use serde::Serialize;

/// What the UI needs to know about the window it runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct WindowLook {
    /// `macos`, `windows` or `linux` (every other OS gets the Linux look).
    pub os: &'static str,
    /// A system material shows through where the UI leaves the background
    /// transparent (the sidebar). When false, the UI paints it solid.
    pub translucent: bool,
}

/// The OS name the UI styles for.
pub fn os_name() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    }
}

/// Applies the window effects that need code and reports the result.
pub fn setup<R: tauri::Runtime>(app: &tauri::App<R>) -> WindowLook {
    let look = WindowLook {
        os: os_name(),
        translucent: apply_effects(app),
    };
    tracing::info!(os = look.os, translucent = look.translucent, "window look");
    look
}

#[cfg(target_os = "macos")]
fn apply_effects<R: tauri::Runtime>(_app: &tauri::App<R>) -> bool {
    // The sidebar material is set in tauri.macos.conf.json.
    true
}

#[cfg(target_os = "windows")]
fn apply_effects<R: tauri::Runtime>(app: &tauri::App<R>) -> bool {
    use tauri::Manager;
    let Some(window) = app.get_webview_window("main") else {
        return false;
    };
    match window_vibrancy::apply_mica(&window, None) {
        Ok(()) => true,
        Err(err) => {
            tracing::info!(error = %err, "Mica is not available; using a solid background");
            false
        }
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn apply_effects<R: tauri::Runtime>(_app: &tauri::App<R>) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_name_is_one_the_ui_styles_for() {
        assert!(["macos", "windows", "linux"].contains(&os_name()));
    }

    #[test]
    fn serializes_as_snake_case_fields() {
        let json = serde_json::to_value(WindowLook {
            os: "macos",
            translucent: true,
        })
        .unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "os": "macos", "translucent": true })
        );
    }
}
