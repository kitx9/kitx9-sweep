//! Language selection for the desktop app: `KITX9_SWEEP_LANG` > the language
//! chosen in the app's switch > config file > `en`. The OS locale is never
//! consulted.
//!
//! The choice made in the switch is the desktop's own setting. It is stored in
//! `desktop-settings.json` in the state directory, never in the user's
//! `config.toml`.

use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n::{self, LANG_ENV, LangSource};
use kitx9_sweep_engine::Config;
use serde::{Deserialize, Serialize};

const SETTINGS_FILE: &str = "desktop-settings.json";

/// The desktop's own settings file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lang: Option<String>,
}

impl DesktopSettings {
    pub fn path_in(state_dir: &Path) -> PathBuf {
        state_dir.join(SETTINGS_FILE)
    }

    /// Reads the settings; a missing or unreadable file gives the defaults.
    pub fn load(state_dir: &Path) -> Self {
        std::fs::read_to_string(Self::path_in(state_dir))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, state_dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(state_dir)?;
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(Self::path_in(state_dir), json)
    }
}

/// Resolves the display language using the same precedence as the CLI
/// (without a CLI flag), with the desktop's saved choice ahead of the config
/// file. `config` comes from `kitx9_sweep_platform::load_config`, the reader
/// every surface shares.
pub fn resolve(config: &Config, settings: &DesktopSettings) -> (Lang, LangSource) {
    let env = std::env::var(LANG_ENV).ok();
    resolve_with(env.as_deref(), config, settings)
}

fn resolve_with(
    env: Option<&str>,
    config: &Config,
    settings: &DesktopSettings,
) -> (Lang, LangSource) {
    let chosen = settings.lang.as_deref().or(config.lang.as_deref());
    i18n::resolve(None, env, chosen).unwrap_or((Lang::En, LangSource::Default))
}

/// The language used for every later call. Cheap to clone; all clones share
/// the same value, so the commands and the tray always agree.
#[derive(Debug, Clone)]
pub struct SharedLang(Arc<RwLock<Lang>>);

impl SharedLang {
    pub fn new(lang: Lang) -> Self {
        Self(Arc::new(RwLock::new(lang)))
    }

    pub fn get(&self) -> Lang {
        *self.0.read().unwrap_or_else(|e| e.into_inner())
    }

    pub fn set(&self, lang: Lang) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = lang;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(lang: Option<&str>) -> Config {
        Config {
            lang: lang.map(str::to_owned),
            ..Config::default()
        }
    }

    fn settings(lang: Option<&str>) -> DesktopSettings {
        DesktopSettings {
            lang: lang.map(str::to_owned),
        }
    }

    #[test]
    fn saved_choice_beats_config_and_env_beats_saved_choice() {
        let (lang, source) = resolve_with(None, &config(Some("en")), &settings(Some("vi")));
        assert_eq!((lang, source), (Lang::Vi, LangSource::Config));
        let (lang, source) = resolve_with(Some("en"), &config(None), &settings(Some("vi")));
        assert_eq!((lang, source), (Lang::En, LangSource::Env));
    }

    #[test]
    fn falls_back_to_config_then_default() {
        let (lang, _) = resolve_with(None, &config(Some("vi")), &settings(None));
        assert_eq!(lang, Lang::Vi);
        let (lang, source) = resolve_with(None, &config(None), &settings(None));
        assert_eq!((lang, source), (Lang::En, LangSource::Default));
    }

    #[test]
    fn settings_round_trip_and_tolerate_garbage() {
        let dir = std::env::temp_dir().join(format!("kitx9-lang-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(DesktopSettings::load(&dir), DesktopSettings::default());
        settings(Some("vi")).save(&dir).expect("save");
        assert_eq!(DesktopSettings::load(&dir), settings(Some("vi")));
        std::fs::write(DesktopSettings::path_in(&dir), "not json").expect("write");
        assert_eq!(DesktopSettings::load(&dir), DesktopSettings::default());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shared_lang_is_seen_by_every_clone() {
        let a = SharedLang::new(Lang::En);
        let b = a.clone();
        a.set(Lang::Vi);
        assert_eq!(b.get(), Lang::Vi);
    }
}
