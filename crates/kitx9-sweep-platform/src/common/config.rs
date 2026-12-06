//! The one reader of `config.toml`. The CLI, the TUI and the desktop app all
//! take their settings (display language, purge retention) from
//! [`load_config`], so no surface parses the file on its own.

use std::path::{Path, PathBuf};

use kitx9_sweep_engine::Config;

use crate::common::env::env_path;

/// Overrides the config file location (used by tests and portable setups).
pub const CONFIG_ENV: &str = "KITX9_SWEEP_CONFIG";

/// Largest config file read; anything bigger is ignored as invalid.
const MAX_CONFIG_BYTES: u64 = 1024 * 1024;

/// `$KITX9_SWEEP_CONFIG`, or `config.toml` in the per-user config directory.
pub fn config_path() -> PathBuf {
    env_path(CONFIG_ENV).unwrap_or_else(|| crate::config_dir().join("config.toml"))
}

/// Reads [`config_path`]. A missing, unreadable or invalid file gives the
/// defaults.
pub fn load_config() -> Config {
    load_config_from(&config_path())
}

/// Reads the config file at `path`. A missing, unreadable, oversized or
/// invalid file gives the defaults.
pub fn load_config_from(path: &Path) -> Config {
    let too_big = std::fs::metadata(path).is_ok_and(|m| m.len() > MAX_CONFIG_BYTES);
    if too_big {
        return Config::default();
    }
    match std::fs::read_to_string(path) {
        Ok(src) => parse_config(&src),
        Err(_) => Config::default(),
    }
}

/// Parses `config.toml` text. Keys read:
///
/// * `lang = "vi"`
/// * `[purge] retention_hours = 96`, or the flat `purge_retention_hours = 96`
///   (the table wins when both are set). A negative or non-integer value is
///   ignored.
///
/// Invalid TOML gives the defaults.
pub fn parse_config(src: &str) -> Config {
    let mut config = Config::default();
    let Ok(table) = toml::from_str::<toml::Table>(src) else {
        return config;
    };
    config.lang = table
        .get("lang")
        .and_then(|v| v.as_str())
        .map(str::to_owned);
    let retention = table
        .get("purge")
        .and_then(|v| v.as_table())
        .and_then(|t| t.get("retention_hours"))
        .or_else(|| table.get("purge_retention_hours"))
        .and_then(|v| v.as_integer());
    if let Some(hours) = retention.filter(|h| *h >= 0) {
        config.purge_retention_hours = hours;
    }
    config
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_engine::usecases::purge::DEFAULT_RETENTION_HOURS;

    use super::*;

    #[test]
    fn parses_lang_and_retention() {
        assert_eq!(parse_config(""), Config::default());
        let c = parse_config("lang = \"vi\"\npurge_retention_hours = 48\n");
        assert_eq!(c.lang.as_deref(), Some("vi"));
        assert_eq!(c.purge_retention_hours, 48);
        assert_eq!(
            parse_config("[purge]\nretention_hours = 24\n").purge_retention_hours,
            24
        );
        assert_eq!(
            parse_config("purge_retention_hours = 1\n[purge]\nretention_hours = 100\n")
                .purge_retention_hours,
            100
        );
    }

    #[test]
    fn invalid_values_fall_back_to_defaults() {
        for src in [
            "purge_retention_hours = -5\n",
            "purge_retention_hours = \"0\"\n",
            "[purge]\nretention_hours = 1.5\n",
            "not valid toml = =",
            "lang = 3\n",
        ] {
            let c = parse_config(src);
            assert_eq!(c.purge_retention_hours, DEFAULT_RETENTION_HOURS, "{src}");
            assert_eq!(c.lang, None, "{src}");
        }
    }

    #[test]
    fn reads_a_file_and_tolerates_a_missing_one() {
        let dir =
            std::env::temp_dir().join(format!("kitx9-sweep-config-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(&path, "lang = \"vi\"\n[purge]\nretention_hours = 0\n").unwrap();
        let c = load_config_from(&path);
        assert_eq!(c.lang.as_deref(), Some("vi"));
        assert_eq!(c.purge_retention_hours, 0);
        assert_eq!(
            load_config_from(&dir.join("missing.toml")),
            Config::default()
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
