//! Settings from the user's `config.toml`, as typed values.
//!
//! `kitx9_sweep_platform::config` finds, reads and parses the file; every
//! surface (CLI, TUI, desktop) takes its settings from the one [`Config`] it
//! returns, so they cannot disagree about what the file says.

use crate::usecases::purge::DEFAULT_RETENTION_HOURS;

/// What `config.toml` sets. Missing or invalid values fall back to the
/// defaults, so a broken file never stops a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// `lang`: the display language code, unvalidated. Language resolution
    /// (`kitx9_sweep_core::i18n::resolve`) ignores a value it does not know.
    pub lang: Option<String>,
    /// `[purge] retention_hours` (or the flat `purge_retention_hours`): how
    /// long trashed items are kept before `purge` deletes them. Never
    /// negative. A value below [`DEFAULT_RETENTION_HOURS`] makes every purge
    /// an immediate one, which needs an interactive terminal.
    pub purge_retention_hours: i64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lang: None,
            purge_retention_hours: DEFAULT_RETENTION_HOURS,
        }
    }
}
