//! Language selection for the desktop app: `KITX9_SWEEP_LANG` > config file > `en`.
//! The OS locale is never consulted.

use std::path::PathBuf;

use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n::{self, LANG_ENV, LangSource};

/// Overrides the config file location (used by tests and portable setups).
pub const CONFIG_ENV: &str = "KITX9_SWEEP_CONFIG";

pub fn config_path() -> PathBuf {
    std::env::var_os(CONFIG_ENV)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| kitx9_sweep_platform::config_dir().join("config.toml"))
}

fn config_lang() -> Option<String> {
    let src = std::fs::read_to_string(config_path()).ok()?;
    let table: toml::Table = toml::from_str(&src).ok()?;
    table.get("lang")?.as_str().map(str::to_owned)
}

/// Resolves the display language using the same precedence as the CLI
/// (without a CLI flag).
pub fn resolve() -> (Lang, LangSource) {
    let env = std::env::var(LANG_ENV).ok();
    i18n::resolve(None, env.as_deref(), config_lang().as_deref())
        .unwrap_or((Lang::En, LangSource::Default))
}
