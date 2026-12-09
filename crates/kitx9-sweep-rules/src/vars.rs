//! Path variables used in rule templates and how templates expand.
//!
//! Templates always use `/` as the separator, on every OS. Expansion splits
//! on `/` and joins components with the OS-native separator via
//! [`std::path::PathBuf`], so a template reads the same in every section.

use std::collections::BTreeMap;
use std::path::PathBuf;

use kitx9_sweep_core::Os;

use crate::RulesError;

/// A template variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Var {
    /// The user's home directory.
    Home,
    /// Per-user cache root: `~/Library/Caches`, `$XDG_CACHE_HOME`, `%LOCALAPPDATA%`.
    Cache,
    /// Per-user config root: `~/Library/Application Support`, `$XDG_CONFIG_HOME`, `%APPDATA%`.
    Config,
    /// Per-user data root: `~/Library/Application Support`, `$XDG_DATA_HOME`, `%LOCALAPPDATA%`.
    Data,
    /// Per-user temp directory: `$TMPDIR`, `/tmp`, `%TEMP%`.
    Temp,
    /// Windows only: `%APPDATA%` (roaming).
    AppData,
    /// Windows only: `%LOCALAPPDATA%`.
    LocalAppData,
    /// The user's Downloads folder: `~/Downloads`, the Windows Known Folder, or
    /// the localized XDG `XDG_DOWNLOAD_DIR`.
    Downloads,
}

impl Var {
    pub const ALL: [Var; 8] = [
        Var::Home,
        Var::Cache,
        Var::Config,
        Var::Data,
        Var::Temp,
        Var::AppData,
        Var::LocalAppData,
        Var::Downloads,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Var::Home => "home",
            Var::Cache => "cache",
            Var::Config => "config",
            Var::Data => "data",
            Var::Temp => "temp",
            Var::AppData => "app_data",
            Var::LocalAppData => "local_app_data",
            Var::Downloads => "downloads",
        }
    }

    pub fn from_name(name: &str) -> Option<Var> {
        Var::ALL.into_iter().find(|v| v.name() == name)
    }

    /// Whether the variable exists on `os`.
    pub const fn available_on(self, os: Os) -> bool {
        match self {
            Var::AppData | Var::LocalAppData => matches!(os, Os::Windows),
            _ => true,
        }
    }
}

/// Variable values for the running OS, supplied by the platform crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathVars {
    pub os: Os,
    values: BTreeMap<Var, PathBuf>,
}

impl PathVars {
    pub fn new(os: Os) -> Self {
        Self {
            os,
            values: BTreeMap::new(),
        }
    }

    pub fn with(mut self, var: Var, value: impl Into<PathBuf>) -> Self {
        self.values.insert(var, value.into());
        self
    }

    pub fn get(&self, var: Var) -> Option<&PathBuf> {
        self.values.get(&var)
    }
}

/// Checks a template without expanding it: it must be absolute or start with
/// a variable available on `os`, and must not contain `..`, `.` or empty
/// components.
pub fn validate(template: &str, os: Os) -> Result<(), RulesError> {
    let err = |message: &str| RulesError::Template {
        template: template.to_owned(),
        message: message.to_owned(),
    };
    let mut parts = template.split('/');
    let first = parts.next().unwrap_or_default();
    if first.is_empty() {
        // Absolute template such as `/private/tmp/...`.
        if os == Os::Windows {
            return Err(err(
                "absolute templates are not allowed for windows; use a variable",
            ));
        }
    } else {
        let name = first
            .strip_prefix('{')
            .and_then(|s| s.strip_suffix('}'))
            .ok_or_else(|| err("must start with `/` or a `{variable}`"))?;
        let var = Var::from_name(name).ok_or_else(|| err("unknown variable"))?;
        if !var.available_on(os) {
            return Err(err(&format!("variable `{name}` does not exist on {os}")));
        }
    }
    for part in parts {
        if part.is_empty() || part == "." || part == ".." {
            return Err(err("empty, `.` or `..` component"));
        }
        if part.contains('{') || part.contains('}') {
            return Err(err("variables are only allowed as the first component"));
        }
    }
    Ok(())
}

/// Expands a template with `vars`. Wildcards (`*`) are kept literally; the
/// scanner resolves them.
pub fn expand(template: &str, vars: &PathVars) -> Result<PathBuf, RulesError> {
    validate(template, vars.os)?;
    let mut parts = template.split('/');
    let first = parts.next().unwrap_or_default();
    let mut path = if first.is_empty() {
        PathBuf::from("/")
    } else {
        let name = &first[1..first.len() - 1];
        let var = Var::from_name(name).expect("validated");
        vars.get(var).cloned().ok_or_else(|| RulesError::Template {
            template: template.to_owned(),
            message: format!("variable `{name}` has no value on this machine"),
        })?
    };
    for part in parts {
        if vars.os == Os::Windows {
            path.push(part);
        } else {
            // Unix templates always use `/`, even when expanded on a Windows host
            // (where `PathBuf::push` would insert `\`).
            let mut s = path.into_os_string();
            if !s.as_encoded_bytes().ends_with(b"/") {
                s.push("/");
            }
            s.push(part);
            path = PathBuf::from(s);
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_templates_per_os() {
        assert!(validate("{home}/.ssh", Os::Linux).is_ok());
        assert!(validate("{local_app_data}/go-build", Os::Windows).is_ok());
        assert!(validate("{local_app_data}/go-build", Os::Macos).is_err());
        assert!(validate("/private/tmp/x.*", Os::Macos).is_ok());
        assert!(validate("/x", Os::Windows).is_err());
        assert!(validate("{nope}/x", Os::Linux).is_err());
        assert!(validate("{home}/../x", Os::Linux).is_err());
        assert!(validate("{home}//x", Os::Linux).is_err());
        assert!(validate("{home}/{cache}", Os::Linux).is_err());
        assert!(validate("relative/x", Os::Linux).is_err());
        for os in [Os::Macos, Os::Windows, Os::Linux] {
            assert!(validate("{downloads}/*.dmg", os).is_ok(), "{os}");
        }
    }

    #[test]
    fn downloads_var_round_trips_and_expands() {
        assert_eq!(Var::from_name("downloads"), Some(Var::Downloads));
        assert_eq!(Var::Downloads.name(), "downloads");
        let vars = PathVars::new(Os::Linux).with(Var::Downloads, "/home/u/Téléchargements");
        assert_eq!(
            expand("{downloads}/*.deb", &vars).unwrap(),
            PathBuf::from("/home/u/Téléchargements/*.deb")
        );
        let no_value = PathVars::new(Os::Linux);
        assert!(expand("{downloads}/*.deb", &no_value).is_err());
    }

    #[test]
    fn expands_with_vars() {
        let vars = PathVars::new(Os::Linux).with(Var::Cache, "/home/u/.cache");
        let expanded = expand("{cache}/go-build", &vars).unwrap();
        assert_eq!(expanded, PathBuf::from("/home/u/.cache/go-build"));
        assert_eq!(expanded.to_string_lossy(), "/home/u/.cache/go-build");
        assert!(expand("{home}/x", &vars).is_err(), "missing value");
    }
}
