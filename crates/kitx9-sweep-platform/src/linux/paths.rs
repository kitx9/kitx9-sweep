use std::path::PathBuf;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var};

use crate::common::env::env_path;

fn home() -> Option<PathBuf> {
    env_path("HOME")
}

/// An XDG base directory: the variable if set and absolute, else `~/<fallback>`.
fn xdg(var: &str, fallback: &str) -> Option<PathBuf> {
    env_path(var)
        .filter(|p| p.is_absolute())
        .or_else(|| home().map(|h| h.join(fallback)))
}

pub fn path_vars() -> PathVars {
    let mut vars = PathVars::new(Os::Linux);
    if let Some(h) = home() {
        vars = vars.with(Var::Home, h);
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
