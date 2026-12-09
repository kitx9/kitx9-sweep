use std::path::PathBuf;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

use crate::common::env::env_path;

/// The Downloads Known Folder, which the user may have relocated.
fn known_folder_downloads() -> Option<PathBuf> {
    // SAFETY: `FOLDERID_Downloads` is a valid KNOWNFOLDERID, the flags and
    // token are the documented defaults, and the returned buffer is
    // NUL-terminated and owned by us: it is copied into a `String` first and
    // then freed exactly once with `CoTaskMemFree`.
    unsafe {
        let wide = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let path = wide.to_string().ok();
        CoTaskMemFree(Some(wide.as_ptr().cast_const().cast()));
        path.filter(|p| !p.is_empty()).map(PathBuf::from)
    }
}

/// The Downloads folder: the Known Folder, else `%USERPROFILE%\Downloads`.
fn downloads_dir(home: Option<&PathBuf>) -> Option<PathBuf> {
    known_folder_downloads().or_else(|| home.map(|h| h.join("Downloads")))
}

pub fn path_vars() -> PathVars {
    let mut vars = PathVars::new(Os::Windows);
    let home = env_path("USERPROFILE");
    if let Some(h) = &home {
        vars = vars.with(Var::Home, h);
    }
    if let Some(d) = downloads_dir(home.as_ref()) {
        vars = vars.with(Var::Downloads, d);
    }
    if let Some(roaming) = env_path("APPDATA") {
        vars = vars.with(Var::AppData, &roaming).with(Var::Config, roaming);
    }
    if let Some(local) = env_path("LOCALAPPDATA") {
        vars = vars
            .with(Var::LocalAppData, &local)
            .with(Var::Cache, &local)
            .with(Var::Data, local);
    }
    vars.with(
        Var::Temp,
        env_path("TEMP").unwrap_or_else(std::env::temp_dir),
    )
}

pub fn state_root() -> Option<PathBuf> {
    env_path("LOCALAPPDATA")
}

pub fn config_root() -> Option<PathBuf> {
    env_path("APPDATA")
}

/// Install directories tools often live in but a session's `PATH` can lack
/// (until the user signs in again after installing them).
pub fn tool_dirs() -> Vec<PathBuf> {
    env_path("ProgramFiles")
        .map(|p| {
            vec![
                p.join("Docker")
                    .join("Docker")
                    .join("resources")
                    .join("bin"),
                p.join("RedHat").join("Podman"),
            ]
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_vars_include_downloads() {
        let vars = path_vars();
        let downloads = vars.get(Var::Downloads).expect("downloads var");
        assert!(downloads.is_absolute());
    }

    #[test]
    fn downloads_falls_back_to_the_profile_folder() {
        let home = PathBuf::from("C:/Users/u");
        let found = downloads_dir(Some(&home)).expect("downloads");
        assert!(found.ends_with("Downloads"));
    }
}
