use std::path::PathBuf;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var};

use crate::common::env::env_path;

fn home() -> Option<PathBuf> {
    env_path("HOME")
}

fn app_support() -> Option<PathBuf> {
    home().map(|h| h.join("Library/Application Support"))
}

pub fn path_vars() -> PathVars {
    let mut vars = PathVars::new(Os::Macos);
    if let Some(h) = home() {
        vars = vars
            .with(Var::Home, &h)
            .with(Var::Cache, h.join("Library/Caches"))
            .with(Var::Config, h.join("Library/Application Support"))
            .with(Var::Data, h.join("Library/Application Support"))
            .with(Var::Downloads, h.join("Downloads"));
    }
    vars.with(
        Var::Temp,
        env_path("TMPDIR").unwrap_or_else(std::env::temp_dir),
    )
}

pub fn state_root() -> Option<PathBuf> {
    app_support()
}

pub fn config_root() -> Option<PathBuf> {
    app_support()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_vars_include_downloads_under_home() {
        let vars = path_vars();
        if let Some(home) = home() {
            assert_eq!(vars.get(Var::Downloads), Some(&home.join("Downloads")));
        } else {
            assert_eq!(vars.get(Var::Downloads), None);
        }
    }
}
