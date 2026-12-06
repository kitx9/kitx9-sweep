use std::path::PathBuf;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var};

use crate::common::env::env_path;

pub fn path_vars() -> PathVars {
    let mut vars = PathVars::new(Os::Windows);
    if let Some(h) = env_path("USERPROFILE") {
        vars = vars.with(Var::Home, h);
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
