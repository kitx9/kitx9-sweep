//! The user's settings: `kitx9-sweep/settings@1`.
//!
//! Stored as `settings.json` in the state directory. With no stored
//! document the defaults apply (no project roots, no exclusions). A file
//! that cannot be read or parsed, or that does not pass [`UserSettings::validate`],
//! is an error: the engine refuses to scan, plan or apply rather than drop
//! the user's exclusions.
//!
//! Exclusions only add to the protected list. Nothing here can remove a
//! built-in protected path.

use std::path::{Path, PathBuf};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::schema_tag;

/// Most entries one list may hold.
pub const MAX_SETTINGS_PATHS: usize = 512;

/// Longest path, in bytes, one entry may hold.
pub const MAX_SETTINGS_PATH_LEN: usize = 4096;

/// `kitx9-sweep/settings@1`. Unknown fields are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UserSettings {
    pub schema: String,
    /// Folders the user keeps projects in. Absolute paths.
    #[serde(default)]
    pub project_roots: Vec<PathBuf>,
    /// Paths the user never wants touched. Absolute paths; each one and
    /// everything inside it is protected at scan, at plan and at apply, on
    /// top of the built-in protected list.
    #[serde(default)]
    pub exclusions: Vec<PathBuf>,
}

impl Default for UserSettings {
    fn default() -> Self {
        Self {
            schema: schema_tag("settings"),
            project_roots: Vec::new(),
            exclusions: Vec::new(),
        }
    }
}

/// Why a settings document is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error("unknown settings schema `{0}`")]
    UnknownSchema(String),
    #[error("{field}: more than {max} entries", max = MAX_SETTINGS_PATHS)]
    TooMany { field: &'static str },
    #[error("{field}: `{path}` is not an absolute path")]
    NotAbsolute { field: &'static str, path: String },
    #[error("{field}: a path is longer than {max} bytes", max = MAX_SETTINGS_PATH_LEN)]
    TooLong { field: &'static str },
}

impl UserSettings {
    /// Checks the schema tag and that every entry is an absolute path of a
    /// sane length. A relative path would mean something different from
    /// every working directory, so it is refused, not resolved.
    pub fn validate(&self) -> Result<(), SettingsError> {
        if self.schema != schema_tag("settings") {
            return Err(SettingsError::UnknownSchema(self.schema.clone()));
        }
        check_paths("project_roots", &self.project_roots)?;
        check_paths("exclusions", &self.exclusions)
    }
}

fn check_paths(field: &'static str, paths: &[PathBuf]) -> Result<(), SettingsError> {
    if paths.len() > MAX_SETTINGS_PATHS {
        return Err(SettingsError::TooMany { field });
    }
    for p in paths {
        if p.as_os_str().len() > MAX_SETTINGS_PATH_LEN {
            return Err(SettingsError::TooLong { field });
        }
        if !is_absolute_anywhere(p) {
            return Err(SettingsError::NotAbsolute {
                field,
                path: p.display().to_string(),
            });
        }
    }
    Ok(())
}

/// Absolute on the OS that wrote it: `/x`, `\x`, `\\server\share`, or a
/// drive letter followed by a separator (`C:\x`, `C:/x`). Checked by text,
/// not by the host, so the same document validates the same everywhere.
/// `C:x` (drive-relative) and `~/x` are not absolute.
fn is_absolute_anywhere(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let b = text.as_bytes();
    match b {
        [b'/' | b'\\', ..] => true,
        [d, b':', b'/' | b'\\', ..] => d.is_ascii_alphabetic(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(roots: &[&str], excl: &[&str]) -> UserSettings {
        UserSettings {
            project_roots: roots.iter().map(PathBuf::from).collect(),
            exclusions: excl.iter().map(PathBuf::from).collect(),
            ..UserSettings::default()
        }
    }

    #[test]
    fn defaults_are_empty_and_valid() {
        let s = UserSettings::default();
        assert_eq!(s.schema, "kitx9-sweep/settings@1");
        assert!(s.project_roots.is_empty() && s.exclusions.is_empty());
        s.validate().unwrap();
    }

    #[test]
    fn absolute_paths_of_any_os_pass() {
        with(
            &["/home/u/code", "C:\\Users\\u\\code"],
            &["/home/u/keep", "D:/data", "\\\\server\\share\\x"],
        )
        .validate()
        .unwrap();
    }

    #[test]
    fn relative_paths_and_bad_schemas_are_refused() {
        for bad in ["keep", "./keep", "~/keep", "C:keep", ""] {
            assert!(
                matches!(
                    with(&[], &[bad]).validate(),
                    Err(SettingsError::NotAbsolute { .. })
                ),
                "{bad}"
            );
            assert!(with(&[bad], &[]).validate().is_err(), "{bad}");
        }
        let s = UserSettings {
            schema: "kitx9-sweep/settings@9".into(),
            ..UserSettings::default()
        };
        assert!(matches!(s.validate(), Err(SettingsError::UnknownSchema(_))));
        let many: Vec<String> = (0..=MAX_SETTINGS_PATHS).map(|i| format!("/p{i}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(matches!(
            with(&[], &many).validate(),
            Err(SettingsError::TooMany { .. })
        ));
        let long = format!("/{}", "a".repeat(MAX_SETTINGS_PATH_LEN));
        assert!(matches!(
            with(&[], &[&long]).validate(),
            Err(SettingsError::TooLong { .. })
        ));
    }

    #[test]
    fn json_round_trips_missing_lists_default_and_unknown_fields_fail() {
        let s = with(&["/a"], &["/b"]);
        let json = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<UserSettings>(&json).unwrap(), s);
        let bare: UserSettings =
            serde_json::from_str(r#"{"schema":"kitx9-sweep/settings@1"}"#).unwrap();
        assert_eq!(bare, UserSettings::default());
        assert!(
            serde_json::from_str::<UserSettings>(
                r#"{"schema":"kitx9-sweep/settings@1","allow":["/"]}"#
            )
            .is_err()
        );
    }
}
