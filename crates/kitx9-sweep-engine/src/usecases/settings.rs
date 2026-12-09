//! The user's settings: project roots and exclusions.
//!
//! Exclusions feed the guard (see [`Engine::active_guard`]): they only add
//! protected paths, never remove a built-in one. A stored file that cannot be
//! read or does not validate is an error for every use case that builds the
//! guard, so a broken file never silently drops an exclusion.

use kitx9_sweep_core::UserSettings;

use crate::{Engine, EngineError};

impl Engine {
    /// The stored settings, or the defaults when there is no file. An
    /// unreadable or invalid file is an error.
    pub fn settings(&self) -> Result<UserSettings, EngineError> {
        let settings = self.ports().state.load_settings()?.unwrap_or_default();
        settings
            .validate()
            .map_err(|e| EngineError::InvalidSettings(e.to_string()))?;
        Ok(settings)
    }

    /// Validates and stores `settings`, replacing the previous ones. Returns
    /// what was stored. Invalid settings are refused and nothing is written.
    pub fn set_settings(&self, settings: UserSettings) -> Result<UserSettings, EngineError> {
        settings
            .validate()
            .map_err(|e| EngineError::InvalidSettings(e.to_string()))?;
        self.ports().state.save_settings(&settings)?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use kitx9_sweep_core::{ErrorCode, UserSettings};

    use crate::EngineError;
    use crate::ports::StateStore;
    use crate::testing::FakeWorld;

    #[test]
    fn missing_settings_are_the_defaults() {
        let w = FakeWorld::new();
        assert_eq!(w.engine.settings().unwrap(), UserSettings::default());
    }

    #[test]
    fn settings_round_trip_and_invalid_ones_are_not_stored() {
        let w = FakeWorld::new();
        let s = UserSettings {
            project_roots: vec![PathBuf::from("/home/u/code")],
            exclusions: vec![PathBuf::from("/home/u/.cache/keep")],
            ..UserSettings::default()
        };
        assert_eq!(w.engine.set_settings(s.clone()).unwrap(), s);
        assert_eq!(w.engine.settings().unwrap(), s);

        let bad = UserSettings {
            exclusions: vec![PathBuf::from("relative/keep")],
            ..UserSettings::default()
        };
        let err = w.engine.set_settings(bad).unwrap_err();
        assert!(matches!(err, EngineError::InvalidSettings(_)), "{err:?}");
        assert_eq!(err.code(), ErrorCode::InvalidArguments);
        assert_eq!(w.engine.settings().unwrap(), s, "the old settings stay");
    }

    #[test]
    fn unreadable_or_invalid_stored_settings_are_errors() {
        let w = FakeWorld::new();
        w.state.set_settings_unreadable();
        assert!(w.engine.settings().is_err());
        let bad = UserSettings {
            exclusions: vec![PathBuf::from("keep")],
            ..UserSettings::default()
        };
        w.state.save_settings(&bad).unwrap();
        assert!(matches!(
            w.engine.settings(),
            Err(EngineError::InvalidSettings(_))
        ));
    }
}
