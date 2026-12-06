//! Language selection: `--lang` > `KITX9_SWEEP_LANG` > config file > `en`.
//! The OS locale is never consulted.

use std::ffi::OsString;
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

/// The `lang` value from the config file, if the file exists and has one.
fn config_lang() -> Option<String> {
    let src = std::fs::read_to_string(config_path()).ok()?;
    let table: toml::Table = toml::from_str(&src).ok()?;
    table.get("lang")?.as_str().map(str::to_owned)
}

/// Final resolution after parsing; the flag was already validated by clap.
pub fn resolve(flag: Option<Lang>) -> (Lang, LangSource) {
    let env = std::env::var(LANG_ENV).ok();
    i18n::resolve(
        flag.map(Lang::code),
        env.as_deref(),
        config_lang().as_deref(),
    )
    .unwrap_or((Lang::En, LangSource::Default))
}

/// Resolution before clap runs, so help text is localized. Scans argv for
/// `--lang X` / `--lang=X`; an invalid value falls back and clap reports it.
pub fn resolve_early(args: &[OsString]) -> Lang {
    let mut flag = None;
    let mut iter = args.iter().skip(1).map(|a| a.to_string_lossy());
    while let Some(arg) = iter.next() {
        if arg == "--" {
            break;
        }
        if arg == "--lang" {
            flag = iter.next().and_then(|v| v.parse().ok());
        } else if let Some(v) = arg.strip_prefix("--lang=") {
            flag = v.parse().ok();
        }
    }
    resolve(flag).0
}
