//! Language selection: `--lang` > `KITX9_SWEEP_LANG` > config file > `en`.
//! The OS locale is never consulted.

use std::ffi::OsString;

use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n::{self, LANG_ENV, LangSource};

/// The `lang` value from the config file, if the file exists and has one.
fn config_lang() -> Option<String> {
    kitx9_sweep_platform::load_config().lang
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
