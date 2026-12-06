//! Language selection for the desktop app: `KITX9_SWEEP_LANG` > config file > `en`.
//! The OS locale is never consulted.

use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n::{self, LANG_ENV, LangSource};
use kitx9_sweep_engine::Config;

/// Resolves the display language using the same precedence as the CLI
/// (without a CLI flag). `config` comes from `kitx9_sweep_platform::load_config`,
/// the reader every surface shares.
pub fn resolve(config: &Config) -> (Lang, LangSource) {
    let env = std::env::var(LANG_ENV).ok();
    i18n::resolve(None, env.as_deref(), config.lang.as_deref())
        .unwrap_or((Lang::En, LangSource::Default))
}
