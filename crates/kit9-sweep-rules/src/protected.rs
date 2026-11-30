//! The hard protected list.
//!
//! Matching covers three cases for a candidate path `p`:
//! 1. a component of `p` matches a protected basename glob (`names`);
//! 2. `p` equals or lies under a protected path;
//! 3. `p` is an ancestor of a protected path (deleting it would delete the
//!    protected path).
//!
//! Comparisons are case-insensitive on macOS and Windows, whose default file
//! systems are case-insensitive. Directories held by running processes and
//! the tool's own state directory are protected too: the engine adds the
//! state directory with [`ProtectedList::add_path`] and checks held
//! directories through its `ProcessProbe` port.

use std::path::{Component, Path, PathBuf};

use kit9_sweep_core::Os;
use serde::Deserialize;

use crate::vars::{self, PathVars};
use crate::{EMBEDDED_PROTECTED, RulesError, glob};

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    paths: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProtectedFile {
    #[serde(default)]
    common: Section,
    #[serde(default)]
    macos: Section,
    #[serde(default)]
    windows: Section,
    #[serde(default)]
    linux: Section,
}

/// Why a path is protected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtectedMatch {
    /// A path component matches this basename glob.
    Name(String),
    /// The path is, or is inside, this protected path.
    Inside(PathBuf),
    /// The path contains this protected path.
    Contains(PathBuf),
}

/// The protected list for one OS, with variables expanded.
#[derive(Debug, Clone)]
pub struct ProtectedList {
    os: Os,
    names: Vec<String>,
    paths: Vec<PathBuf>,
}

impl ProtectedList {
    /// Builds the embedded list for `vars.os`. Templates whose variable has
    /// no value on this machine are skipped (nothing to protect there).
    pub fn embedded(vars: &PathVars) -> Result<Self, RulesError> {
        Self::from_source(EMBEDDED_PROTECTED, vars)
    }

    pub fn from_source(src: &str, vars: &PathVars) -> Result<Self, RulesError> {
        let file: ProtectedFile = toml::from_str(src).map_err(|e| RulesError::Parse {
            file: "protected.toml".into(),
            message: e.to_string(),
        })?;
        // Validate every OS section so a bad template fails on any host.
        for (os, section) in [
            (Os::Macos, &file.macos),
            (Os::Windows, &file.windows),
            (Os::Linux, &file.linux),
        ] {
            for t in file.common.paths.iter().chain(&section.paths) {
                vars::validate(t, os)?;
            }
        }
        let os_section = match vars.os {
            Os::Macos => file.macos,
            Os::Windows => file.windows,
            Os::Linux => file.linux,
        };
        let mut list = Self {
            os: vars.os,
            names: vec![],
            paths: vec![],
        };
        for n in file.common.names.into_iter().chain(os_section.names) {
            list.add_name(n);
        }
        for t in file.common.paths.iter().chain(&os_section.paths) {
            if let Ok(p) = vars::expand(t, vars) {
                list.add_path(p);
            }
        }
        Ok(list)
    }

    /// Adds a basename glob. The list can only grow.
    pub fn add_name(&mut self, name: impl Into<String>) {
        self.names.push(name.into());
    }

    /// Adds a protected path. The list can only grow.
    pub fn add_path(&mut self, path: impl Into<PathBuf>) {
        self.paths.push(path.into());
    }

    fn case_insensitive(&self) -> bool {
        matches!(self.os, Os::Macos | Os::Windows)
    }

    /// Returns why `path` is protected, or `None`.
    pub fn check(&self, path: &Path) -> Option<ProtectedMatch> {
        let ci = self.case_insensitive();
        let comps = components(path);
        for name in &self.names {
            if comps.iter().any(|c| glob::matches(name, c, ci)) {
                return Some(ProtectedMatch::Name(name.clone()));
            }
        }
        for protected in &self.paths {
            let pc = components(protected);
            if prefix_matches(&pc, &comps, ci) {
                return Some(ProtectedMatch::Inside(protected.clone()));
            }
            if prefix_matches(&comps, &pc, ci) {
                return Some(ProtectedMatch::Contains(protected.clone()));
            }
        }
        None
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        self.check(path).is_some()
    }
}

fn components(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            Component::Prefix(p) => Some(p.as_os_str().to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// Whether `pattern` (components, may hold `*`) is a prefix of `path`.
fn prefix_matches(pattern: &[String], path: &[String], ci: bool) -> bool {
    pattern.len() <= path.len()
        && pattern
            .iter()
            .zip(path)
            .all(|(p, c)| glob::matches(p, c, ci))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Var;

    fn mac() -> ProtectedList {
        let vars = PathVars::new(Os::Macos)
            .with(Var::Home, "/Users/me")
            .with(Var::Cache, "/Users/me/Library/Caches");
        ProtectedList::embedded(&vars).unwrap()
    }

    #[test]
    fn embedded_list_validates_for_every_os() {
        for os in Os::ALL {
            let vars = PathVars::new(os).with(Var::Home, "/h");
            ProtectedList::embedded(&vars).unwrap();
        }
    }

    #[test]
    fn matches_names_paths_and_ancestors() {
        let p = mac();
        assert!(matches!(
            p.check(Path::new("/Users/me/.ssh/id_ed25519")),
            Some(ProtectedMatch::Inside(_))
        ));
        assert!(matches!(
            p.check(Path::new("/Users/me/Library/HTTPStorages")),
            Some(ProtectedMatch::Inside(_))
        ));
        assert!(matches!(
            p.check(Path::new("/Users/me/Library")),
            Some(ProtectedMatch::Contains(_))
        ));
        assert!(matches!(
            p.check(Path::new(
                "/Users/me/Library/Application Support/Google/Chrome/Default/Cookies"
            )),
            Some(ProtectedMatch::Name(_))
        ));
        assert!(p.is_protected(Path::new("/Users/me/proj/.env.local")));
        assert!(p.is_protected(Path::new("/private/tmp/com.apple.launchd.AbC123/Listeners")));
        assert!(
            p.is_protected(Path::new("/users/ME/.SSH")),
            "case-insensitive on macOS"
        );
        assert!(!p.is_protected(Path::new("/Users/me/Library/Caches/go-build")));
        assert!(!p.is_protected(Path::new("/Users/me/Library/Developer/Xcode/DerivedData")));
    }

    #[test]
    fn list_only_grows() {
        let mut p = mac();
        assert!(!p.is_protected(Path::new("/state/kit9-sweep/plans")));
        p.add_path("/state/kit9-sweep");
        assert!(p.is_protected(Path::new("/state/kit9-sweep/plans")));
    }
}
