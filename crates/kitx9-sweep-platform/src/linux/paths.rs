use std::path::PathBuf;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var};

use crate::common::env::env_path;
use crate::common::userdirs;

fn home() -> Option<PathBuf> {
    env_path("HOME")
}

/// An XDG base directory: the variable if set and absolute, else `~/<fallback>`.
fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    env_path(var)
        .filter(|p| p.is_absolute())
        .or_else(|| home().map(|h| h.join(fallback)))
}

/// The Downloads folder: the `XDG_DOWNLOAD_DIR` entry of `user-dirs.dirs`
/// (localized by the desktop, e.g. `~/Téléchargements`), else `~/Downloads`.
fn downloads_dir() -> Option<PathBuf> {
    let home = home()?;
    let from_file = xdg("XDG_CONFIG_HOME", ".config")
        .and_then(|dir| std::fs::read_to_string(dir.join("user-dirs.dirs")).ok())
        .and_then(|text| userdirs::parse_download_dir(&text, &home));
    Some(from_file.unwrap_or_else(|| home.join("Downloads")))
}

pub fn path_vars() -> PathVars {
    let mut vars = PathVars::new(Os::Linux);
    if let Some(h) = home() {
        vars = vars.with(Var::Home, h);
    }
    if let Some(d) = downloads_dir() {
        vars = vars.with(Var::Downloads, d);
    }
    for (var, env, fallback) in [
        (Var::Cache, "XDG_CACHE_HOME", ".cache"),
        (Var::Config, "XDG_CONFIG_HOME", ".config"),
        (Var::Data, "XDG_DATA_HOME", ".local/share"),
    ] {
        if let Some(p) = xdg(env, fallback) {
            vars = vars.with(var, p);
        }
    }
    vars.with(
        Var::Temp,
        env_path("TMPDIR").unwrap_or_else(std::env::temp_dir),
    )
}

pub fn state_root() -> Option<PathBuf> {
    xdg("XDG_STATE_HOME", ".local/state")
}

pub fn config_root() -> Option<PathBuf> {
    xdg("XDG_CONFIG_HOME", ".config")
}

/// Install directories tools often live in but a desktop session's `PATH`
/// can lack.
pub fn tool_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
    }
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_vars_include_a_downloads_folder_under_home() {
        let vars = path_vars();
        if home().is_some() {
            let downloads = vars.get(Var::Downloads).expect("downloads var");
            assert!(downloads.is_absolute());
        } else {
            assert_eq!(vars.get(Var::Downloads), None);
        }
    }
}
