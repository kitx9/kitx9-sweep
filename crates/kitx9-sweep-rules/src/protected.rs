//! The hard protected list.
//!
//! Matching covers these cases for a candidate path `p`:
//! 1. a component of `p` matches a protected basename glob (`names`), or a
//!    key or token file glob (`secret_names`) outside a dependency store;
//! 2. `p` equals or lies under a protected path;
//! 3. `p` is an ancestor of a protected path (deleting it would delete the
//!    protected path);
//! 4. `p` lies inside a browser profile root, unless it is inside one of the
//!    cache directories the embedded list names (`cache_dirs`).
//!
//! Case 2 has one narrow carve-out: an `exempt_paths` template of the
//! embedded list names entries strictly inside an embedded protected path
//! that rules may still clean (the session transcripts inside
//! `~/.claude/projects`). The carve-out lifts only the embedded paths that
//! contain the exemption; names, secret names, profile roots, every other
//! protected path (such as `~/.claude/projects/*/memory`), user additions,
//! exclusions and the state directory still apply.
//!
//! Paths are normalised lexically before any comparison: `.`, `..`, repeated
//! and trailing separators are resolved, so `a/b/../.ssh/` equals `a/.ssh`.
//! Comparisons are case-insensitive on macOS and Windows, whose default file
//! systems are case-insensitive. On Windows both separators are accepted, a
//! `\\?\` prefix is dropped, and trailing dots and spaces and NTFS stream
//! suffixes (`name:stream`) are ignored, as the OS ignores them. 8.3 short
//! names cannot be resolved without I/O; the scanner never produces them.
//! Directories held by running processes are checked by the engine through
//! its `ProcessProbe` port.
//!
//! Dependency stores (a `dependency_dirs` component such as `node_modules`,
//! or a `dependency_stores` path such as the cargo registry) hold unpacked
//! copies of published packages, which ship public test keys and
//! certificates. A `secret_names` match inside one does not count, so those
//! stores stay cleanable; `names` and `paths` still apply there.
//!
//! The list only grows. [`ProtectedList::extend_from_user`] accepts a user
//! rule file that can add names, paths and browser profile roots; it has no
//! way to remove an entry or to add a cache exemption or an exempt path.

use std::path::{Path, PathBuf};

use kitx9_sweep_core::Os;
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
    #[serde(default)]
    browser_profiles: Vec<String>,
    #[serde(default)]
    cache_dirs: Vec<String>,
    #[serde(default)]
    secret_names: Vec<String>,
    #[serde(default)]
    dependency_dirs: Vec<String>,
    #[serde(default)]
    dependency_stores: Vec<String>,
    #[serde(default)]
    exempt_paths: Vec<String>,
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

/// What a user rule file may contain: additions only.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct UserSection {
    #[serde(default)]
    names: Vec<String>,
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    browser_profiles: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct UserFile {
    #[serde(default)]
    common: UserSection,
    #[serde(default)]
    macos: UserSection,
    #[serde(default)]
    windows: UserSection,
    #[serde(default)]
    linux: UserSection,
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
    /// Key and token file globs; ignored inside a dependency store.
    secret_names: Vec<String>,
    dependency_dirs: Vec<String>,
    dependency_stores: Vec<Vec<String>>,
    /// Protected paths; the flag says whether an `exempt_paths` entry may
    /// lift it (embedded entries only).
    paths: Vec<(PathBuf, Vec<String>, bool)>,
    /// Components of the embedded `exempt_paths` templates.
    exempt: Vec<Vec<String>>,
    /// Browser profile roots; the flag says whether cache dirs are exempt.
    profiles: Vec<(PathBuf, Vec<String>, bool)>,
    cache_names: Vec<String>,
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
            for t in file
                .common
                .paths
                .iter()
                .chain(&file.common.browser_profiles)
                .chain(&file.common.dependency_stores)
                .chain(&file.common.exempt_paths)
                .chain(&section.paths)
                .chain(&section.browser_profiles)
                .chain(&section.dependency_stores)
                .chain(&section.exempt_paths)
            {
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
            secret_names: vec![],
            dependency_dirs: vec![],
            dependency_stores: vec![],
            paths: vec![],
            exempt: vec![],
            profiles: vec![],
            cache_names: vec![],
        };
        list.cache_names.extend(
            file.common
                .cache_dirs
                .into_iter()
                .chain(os_section.cache_dirs),
        );
        for n in file.common.names.into_iter().chain(os_section.names) {
            list.add_name(n);
        }
        list.secret_names.extend(
            file.common
                .secret_names
                .into_iter()
                .chain(os_section.secret_names),
        );
        list.dependency_dirs.extend(
            file.common
                .dependency_dirs
                .into_iter()
                .chain(os_section.dependency_dirs),
        );
        for t in file
            .common
            .dependency_stores
            .iter()
            .chain(&os_section.dependency_stores)
        {
            if let Ok(p) = vars::expand(t, vars) {
                list.dependency_stores.push(components(&p, list.os));
            }
        }
        for t in file.common.paths.iter().chain(&os_section.paths) {
            if let Ok(p) = vars::expand(t, vars) {
                let comps = components(&p, list.os);
                list.paths.push((p, comps, true));
            }
        }
        for t in file
            .common
            .exempt_paths
            .iter()
            .chain(&os_section.exempt_paths)
        {
            let Ok(p) = vars::expand(t, vars) else {
                continue;
            };
            let comps = components(&p, list.os);
            // An exemption must lie strictly inside an embedded protected
            // path; anything else is a mistake in the list.
            let inside = list.paths.iter().any(|(_, pc, _)| {
                pc.len() < comps.len() && prefix_matches(pc, &comps, list.case_insensitive())
            });
            if !inside {
                return Err(RulesError::Template {
                    template: t.clone(),
                    message: "exempt path must lie inside a protected path".into(),
                });
            }
            list.exempt.push(comps);
        }
        for t in file
            .common
            .browser_profiles
            .iter()
            .chain(&os_section.browser_profiles)
        {
            if let Ok(p) = vars::expand(t, vars) {
                let comps = components(&p, list.os);
                list.profiles.push((p, comps, true));
            }
        }
        Ok(list)
    }

    /// Adds the entries of a user rule file. The file can only add: it has
    /// no key that removes an entry or exempts a directory, and unknown keys
    /// (such as `allow` or `cache_dirs`) are errors. On error nothing is
    /// added.
    pub fn extend_from_user(&mut self, src: &str, vars: &PathVars) -> Result<(), RulesError> {
        let file: UserFile = toml::from_str(src).map_err(|e| RulesError::Parse {
            file: "user protected rules".into(),
            message: e.to_string(),
        })?;
        for (os, section) in [
            (Os::Macos, &file.macos),
            (Os::Windows, &file.windows),
            (Os::Linux, &file.linux),
        ] {
            for t in file
                .common
                .paths
                .iter()
                .chain(&file.common.browser_profiles)
                .chain(&section.paths)
                .chain(&section.browser_profiles)
            {
                vars::validate(t, os)?;
            }
        }
        let os_section = match vars.os {
            Os::Macos => file.macos,
            Os::Windows => file.windows,
            Os::Linux => file.linux,
        };
        for n in file.common.names.into_iter().chain(os_section.names) {
            self.add_name(n);
        }
        for t in file.common.paths.iter().chain(&os_section.paths) {
            if let Ok(p) = vars::expand(t, vars) {
                self.add_path(p);
            }
        }
        for t in file
            .common
            .browser_profiles
            .iter()
            .chain(&os_section.browser_profiles)
        {
            if let Ok(p) = vars::expand(t, vars) {
                self.add_browser_profile(p);
            }
        }
        Ok(())
    }

    /// Adds a basename glob. The list can only grow.
    pub fn add_name(&mut self, name: impl Into<String>) {
        self.names.push(name.into());
    }

    /// Adds a protected path. The list can only grow.
    pub fn add_path(&mut self, path: impl Into<PathBuf>) {
        let p = path.into();
        let comps = components(&p, self.os);
        self.paths.push((p, comps, false));
    }

    /// Adds a browser profile root. Everything inside is protected; roots
    /// added here have no cache exemption.
    pub fn add_browser_profile(&mut self, path: impl Into<PathBuf>) {
        let p = path.into();
        let comps = components(&p, self.os);
        self.profiles.push((p, comps, false));
    }

    fn case_insensitive(&self) -> bool {
        self.os.case_insensitive()
    }

    /// Returns why `path` is protected, or `None`.
    pub fn check(&self, path: &Path) -> Option<ProtectedMatch> {
        let ci = self.case_insensitive();
        let comps = components(path, self.os);
        for name in &self.names {
            if comps.iter().any(|c| glob::matches(name, c, ci)) {
                return Some(ProtectedMatch::Name(name.clone()));
            }
        }
        for (protected, pc, exemptible) in &self.paths {
            if prefix_matches(pc, &comps, ci) {
                if *exemptible && self.is_exempt(pc, &comps, ci) {
                    continue;
                }
                return Some(ProtectedMatch::Inside(protected.clone()));
            }
            if prefix_matches(&comps, pc, ci) {
                return Some(ProtectedMatch::Contains(protected.clone()));
            }
        }
        for (root, rc, exempt_caches) in &self.profiles {
            if prefix_matches(rc, &comps, ci) {
                if *exempt_caches && self.is_cache_exempt(&comps[rc.len()..], ci) {
                    continue;
                }
                return Some(ProtectedMatch::Inside(root.clone()));
            }
            if prefix_matches(&comps, rc, ci) {
                return Some(ProtectedMatch::Contains(root.clone()));
            }
        }
        if !self.secret_names.is_empty() {
            // Components from `floor` on lie inside a dependency store.
            let floor = self.dependency_floor(&comps, ci);
            for name in &self.secret_names {
                if comps[..floor].iter().any(|c| glob::matches(name, c, ci)) {
                    return Some(ProtectedMatch::Name(name.clone()));
                }
            }
        }
        None
    }

    /// Index of the first component of `comps` that lies inside a dependency
    /// store: the one after a `dependency_dirs` component or after a
    /// `dependency_stores` path. `comps.len()` when there is none.
    fn dependency_floor(&self, comps: &[String], ci: bool) -> usize {
        let by_dir = comps
            .iter()
            .position(|c| self.dependency_dirs.iter().any(|d| glob::matches(d, c, ci)))
            .map(|i| i + 1);
        let by_store = self
            .dependency_stores
            .iter()
            .filter(|s| prefix_matches(s, comps, ci))
            .map(Vec::len)
            .min();
        by_dir
            .into_iter()
            .chain(by_store)
            .min()
            .unwrap_or(comps.len())
    }

    /// Whether `comps` is, or lies inside, an exempt path that the protected
    /// path `pc` contains.
    fn is_exempt(&self, pc: &[String], comps: &[String], ci: bool) -> bool {
        self.exempt.iter().any(|e| {
            pc.len() < e.len() && prefix_matches(pc, e, ci) && prefix_matches(e, comps, ci)
        })
    }

    /// `rel` is the part below a profile root. A cache directory sits at the
    /// root (`User Data/Cache`) or directly in a profile (`Default/Cache`).
    fn is_cache_exempt(&self, rel: &[String], ci: bool) -> bool {
        rel.iter()
            .take(2)
            .any(|c| self.cache_names.iter().any(|n| glob::matches(n, c, ci)))
    }

    pub fn is_protected(&self, path: &Path) -> bool {
        self.check(path).is_some()
    }
}

/// Lexically normalised components of `path` for `os`.
///
/// Resolves `.` and `..` (a `..` at the root is dropped, as the OS does) and
/// ignores empty components, so repeated and trailing separators do nothing.
/// Never touches the file system and never follows links.
fn components(path: &Path, os: Os) -> Vec<String> {
    let raw = path.to_string_lossy();
    let win = os == Os::Windows;
    let text: String = if win {
        raw.replace('\\', "/")
    } else {
        raw.into_owned()
    };
    let text = if win {
        // `\\?\C:\x` and `\\.\C:\x` name the same path as `C:\x`.
        text.strip_prefix("//?/")
            .or_else(|| text.strip_prefix("//./"))
            .map(str::to_owned)
            .unwrap_or(text)
    } else {
        text
    };
    let mut out: Vec<String> = Vec::new();
    let has_drive = |out: &Vec<String>| win && out.first().is_some_and(|c| is_drive(c));
    for (i, part) in text.split('/').enumerate() {
        let mut part = part;
        if win && !(i == 0 && is_drive(part)) {
            // The OS ignores a stream suffix and trailing dots and spaces.
            part = part.split(':').next().unwrap_or("");
            if part != "." && part != ".." {
                part = part.trim_end_matches(['.', ' ']);
            }
        }
        match part {
            "" | "." => {}
            ".." => {
                let floor = usize::from(has_drive(&out));
                if out.len() > floor {
                    out.pop();
                }
            }
            c => out.push(c.to_owned()),
        }
    }
    out
}

fn is_drive(c: &str) -> bool {
    let b = c.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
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
        assert!(!p.is_protected(Path::new("/state/kitx9-sweep/plans")));
        p.add_path("/state/kitx9-sweep");
        assert!(p.is_protected(Path::new("/state/kitx9-sweep/plans")));
    }

    fn vars_for(os: Os, home: &str) -> PathVars {
        let vars = PathVars::new(os).with(Var::Home, home);
        match os {
            Os::Macos => vars
                .with(Var::Data, format!("{home}/Library/Application Support"))
                .with(Var::Config, format!("{home}/Library/Application Support"))
                .with(Var::Cache, format!("{home}/Library/Caches")),
            Os::Linux => vars
                .with(Var::Data, format!("{home}/.local/share"))
                .with(Var::Config, format!("{home}/.config"))
                .with(Var::Cache, format!("{home}/.cache")),
            Os::Windows => vars
                .with(Var::AppData, format!("{home}/AppData/Roaming"))
                .with(Var::Config, format!("{home}/AppData/Roaming"))
                .with(Var::Cache, format!("{home}/AppData/Local"))
                .with(Var::LocalAppData, format!("{home}/AppData/Local")),
        }
    }

    fn list(os: Os, home: &str) -> ProtectedList {
        ProtectedList::embedded(&vars_for(os, home)).unwrap()
    }

    fn win() -> ProtectedList {
        list(Os::Windows, "C:/Users/me")
    }

    fn lin() -> ProtectedList {
        list(Os::Linux, "/home/me")
    }

    #[test]
    fn every_common_entry_on_every_os() {
        for (os, home) in [
            (Os::Macos, "/Users/me"),
            (Os::Linux, "/home/me"),
            (Os::Windows, "C:/Users/me"),
        ] {
            let l = list(os, home);
            for d in [".ssh", ".gnupg", ".aws", ".kube", ".config/gh"] {
                assert!(
                    l.is_protected(Path::new(&format!("{home}/{d}"))),
                    "{os} {d}"
                );
                assert!(
                    l.is_protected(Path::new(&format!("{home}/{d}/inner/file"))),
                    "{os} {d} inner"
                );
            }
            for n in [
                "Cookies",
                "Cookies-journal",
                "Login Data",
                "Login Data-journal",
                "cookies.sqlite",
                "key4.db",
                "logins.json",
                ".env",
                ".env.local",
                ".env.production",
            ] {
                assert!(
                    l.is_protected(Path::new(&format!("{home}/work/app/{n}"))),
                    "{os} {n}"
                );
            }
            assert!(!l.is_protected(Path::new(&format!("{home}/work/app/envfile"))));
            assert!(!l.is_protected(Path::new(&format!("{home}/work/app/x.env"))));
        }
    }

    #[test]
    fn macos_entries() {
        let l = mac();
        for p in [
            "/Users/me/Library/HTTPStorages/x",
            "/Users/me/Library/Cookies/Cookies.binarycookies",
            "/Users/me/Library/Keychains/login.keychain-db",
            "/Users/me/Library/Application Support/Firefox/Profiles/a.default/key4.db",
            "/Users/me/Library/Application Support/Firefox/Profiles/a.default/logins.json",
            "/Users/me/Library/Application Support/Firefox/Profiles/a.default/cookies.sqlite",
            "/Users/me/Library/Application Support/Google/Chrome/Default/Login Data",
            "/private/tmp/com.apple.launchd.AbC/Listeners",
            "/tmp/com.apple.launchd.AbC",
            "/Users/me/.config/gh/hosts.yml",
        ] {
            assert!(l.is_protected(Path::new(p)), "{p}");
        }
        assert!(!l.is_protected(Path::new("/private/tmp/other-dir")));
        assert!(!l.is_protected(Path::new("/private/tmp/com.apple.launchdX")));
    }

    #[test]
    fn windows_entries() {
        let l = win();
        for p in [
            "C:/Users/me/AppData/Roaming/Microsoft/Credentials/abc",
            "C:/Users/me/AppData/Local/Microsoft/Credentials/abc",
            "C:/Users/me/AppData/Roaming/Microsoft/Protect/S-1-5/key",
            "C:/Users/me/AppData/Local/Microsoft/Protect",
            "C:/Users/me/AppData/Roaming/Microsoft/Vault/x",
            "C:/Users/me/AppData/Local/Microsoft/Vault",
            "C:/Users/me/AppData/Roaming/GitHub CLI/hosts.yml",
            "C:/Users/me/AppData/Local/Google/Chrome/User Data/Default/History",
            "C:/Users/me/AppData/Local/Google/Chrome/User Data/Local State",
            "C:/Users/me/AppData/Local/Google/Chrome/User Data/Default/Network/Cookies",
            "C:/Users/me/AppData/Local/Microsoft/Edge/User Data/Default/Login Data",
            "C:/Users/me/AppData/Local/BraveSoftware/Brave-Browser/User Data/Default/Preferences",
            // A path that contains a protected one is protected too.
            "C:/Users/me/AppData/Local/Microsoft",
        ] {
            assert!(l.is_protected(Path::new(p)), "{p}");
        }
        assert!(!l.is_protected(Path::new("C:/Users/me/AppData/Local/Temp/x")));
    }

    #[test]
    fn windows_browser_cache_dirs_are_cleanable() {
        let l = win();
        let root = "C:/Users/me/AppData/Local/Google/Chrome/User Data";
        for p in [
            "Default/Cache",
            "Default/Cache/Cache_Data/f_000001",
            "Default/Code Cache/js",
            "Default/GPUCache",
            "ShaderCache",
            "Profile 2/GPUCache/x",
        ] {
            assert!(!l.is_protected(Path::new(&format!("{root}/{p}"))), "{p}");
        }
        // Not exempt: other data, deeper "Cache" names, and bypass attempts.
        for p in [
            "Default/History",
            "Default/Extensions/abc/Cache",
            "Default/Cache/../Cookies",
            "Default/Cache/../History",
            "Default/Cache/../../Local State",
            "Default/Cache/../../../User Data",
        ] {
            assert!(l.is_protected(Path::new(&format!("{root}/{p}"))), "{p}");
        }
        assert!(l.is_protected(Path::new(root)));
    }

    #[test]
    fn linux_entries() {
        let l = lin();
        for p in [
            "/home/me/.local/share/keyrings/login.keyring",
            "/home/me/.pki/nssdb/cert9.db",
            "/home/me/.config/gh/hosts.yml",
        ] {
            assert!(l.is_protected(Path::new(p)), "{p}");
        }
        assert!(!l.is_protected(Path::new("/home/me/.cache/go-build")));
    }

    #[test]
    fn bypass_dot_dot_and_separators() {
        let l = lin();
        for p in [
            "/home/me/x/../.ssh/id",
            "/home/me/./.ssh",
            "/home/me//.ssh//id",
            "/home/me/.ssh/",
            "/home/me/.ssh/.",
            "/home/me/.ssh/sub/..",
            "/home/me/a/b/../../.aws/credentials",
            "/../home/me/.ssh",
            "/../../../home/me/.ssh",
            "/home/me/.ssh/../.ssh/id",
            // The ancestor case survives the same tricks.
            "/home/me/work/..",
            "/home/me/",
        ] {
            assert!(l.is_protected(Path::new(p)), "{p}");
        }
        // `..` that leaves a protected dir is not protected by it.
        assert!(!l.is_protected(Path::new("/home/me/.ssh/../.cache/x")));
        assert!(!l.is_protected(Path::new("/home/me/work/../.cache/x")));
    }

    #[test]
    fn linux_is_case_sensitive() {
        let l = lin();
        assert!(!l.is_protected(Path::new("/home/me/.SSH")));
        assert!(!l.is_protected(Path::new("/home/me/work/COOKIES")));
    }

    #[test]
    fn case_insensitive_on_macos_and_windows() {
        let m = mac();
        for p in [
            "/USERS/ME/.SSH/ID",
            "/users/me/library/keychains/login.keychain-db",
            "/users/me/LIBRARY/httpstorages",
            "/Users/me/proj/.ENV.local",
            "/Users/me/x/LOGIN DATA",
            "/PRIVATE/TMP/COM.APPLE.LAUNCHD.X",
        ] {
            assert!(m.is_protected(Path::new(p)), "{p}");
        }
        let w = win();
        for p in [
            "c:/users/ME/appdata/roaming/MICROSOFT/credentials/x",
            "C:/USERS/me/AppData/Local/GOOGLE/CHROME/USER DATA/default/history",
            "C:/Users/me/.SSH",
            "C:/Users/me/AppData/Roaming/microsoft/vault",
        ] {
            assert!(w.is_protected(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn windows_path_forms() {
        let w = win();
        for p in [
            r"C:\Users\me\.ssh\id_rsa",
            r"C:\Users\me\AppData\Roaming\Microsoft\Credentials",
            r"\\?\C:\Users\me\.ssh",
            r"C:\Users\me\work\..\.ssh",
            r"C:\Users\me\.ssh\",
            r"C:\Users\me\.ssh.",
            r"C:\Users\me\.ssh ",
            r"C:\Users\me\.ssh...",
            r"C:\Users\me\work\Cookies:Zone.Identifier",
            r"C:\Users\me\work\Cookies.",
            r"C:\Users\me\.ssh::$INDEX_ALLOCATION",
            r"C:\Users\..\..\Users\me\.ssh",
            r"C:\..\..\Users\me\.ssh",
            "C:/Users/me\\.ssh",
        ] {
            assert!(w.is_protected(Path::new(p)), "{p}");
        }
        assert!(!w.is_protected(Path::new(r"C:\Users\me\work\notes.txt")));
    }

    #[test]
    fn unix_backslash_is_a_plain_character() {
        let l = lin();
        assert!(!l.is_protected(Path::new(r"/home/me/x\..\.ssh")));
    }

    #[test]
    fn user_rules_only_add() {
        let vars = vars_for(Os::Linux, "/home/me");
        let mut l = lin();
        l.extend_from_user(
            r#"
            [common]
            names = ["secrets.yml"]
            paths = ["{home}/vault-notes"]
            [linux]
            paths = ["/srv/private"]
            "#,
            &vars,
        )
        .unwrap();
        assert!(l.is_protected(Path::new("/x/secrets.yml")));
        assert!(l.is_protected(Path::new("/home/me/vault-notes/a")));
        assert!(l.is_protected(Path::new("/srv/private/a/../b")));
        // Everything built in is still there.
        assert!(l.is_protected(Path::new("/home/me/.ssh/id")));
        assert!(l.is_protected(Path::new("/p/.env.local")));
    }

    #[test]
    fn user_rules_cannot_remove_or_exempt() {
        let vars = vars_for(Os::Linux, "/home/me");
        let before = lin();
        for src in [
            "[common]\nremove = [\"{home}/.ssh\"]",
            "[common]\nallow = [\"{home}/.ssh\"]",
            "[common]\nunprotect = [\"{home}/.ssh\"]",
            "[common]\ncache_dirs = [\"History\"]",
            "[linux]\ncache_dirs = [\"keyrings\"]",
            "[common]\ndependency_dirs = [\".ssh\"]",
            "[common]\ndependency_stores = [\"{home}\"]",
            "[linux]\ndependency_stores = [\"{home}\"]",
            "[common]\nsecret_names = [\"x.pem\"]",
            "[common]\nexempt_paths = [\"{home}/.claude/projects/*/*.jsonl\"]",
            "[linux]\nexempt_paths = [\"{home}/.ssh/x\"]",
            "exclude = [\"{home}/.ssh\"]",
            "[common]\nnames = \"not-a-list\"",
            "[common]\npaths = [\"{home}/../etc\"]",
            "[common]\npaths = [\"relative/path\"]",
        ] {
            let mut l = before.clone();
            assert!(l.extend_from_user(src, &vars).is_err(), "{src}");
            assert!(l.is_protected(Path::new("/home/me/.ssh/id")), "{src}");
        }
        // An invalid file adds nothing, not even its valid part.
        let mut l = before.clone();
        assert!(
            l.extend_from_user(
                "[common]\nnames = [\"keepme\"]\npaths = [\"{home}/../x\"]",
                &vars
            )
            .is_err()
        );
        assert!(!l.is_protected(Path::new("/a/keepme")));
    }

    #[test]
    fn user_browser_profile_has_no_cache_exemption() {
        let vars = vars_for(Os::Windows, "C:/Users/me");
        let mut w = win();
        w.extend_from_user(
            "[windows]\nbrowser_profiles = [\"{local_app_data}/Acme/User Data\"]",
            &vars,
        )
        .unwrap();
        let root = "C:/Users/me/AppData/Local/Acme/User Data";
        assert!(w.is_protected(Path::new(&format!("{root}/Default/History"))));
        assert!(w.is_protected(Path::new(&format!("{root}/Default/Cache"))));
    }

    #[test]
    fn lookalikes_are_not_protected() {
        let l = lin();
        for p in [
            "/home/me/.sshx",
            "/home/me/x.ssh",
            "/home/me/.config/ghx",
            "/home/me/.awsome",
            "/home/other/.ssh",
        ] {
            assert!(!l.is_protected(Path::new(p)), "{p}");
        }
        // `.config` contains `.config/gh`, so it is protected as an ancestor.
        assert!(l.is_protected(Path::new("/home/me/.config")));
    }

    const HOMES: [(Os, &str); 3] = [
        (Os::Macos, "/Users/me"),
        (Os::Linux, "/home/me"),
        (Os::Windows, "C:/Users/me"),
    ];

    #[test]
    fn agent_and_developer_credentials_on_every_os() {
        for (os, home) in HOMES {
            let l = list(os, home);
            for d in [
                ".claude",
                ".claude/.credentials.json",
                ".claude/history.jsonl",
                ".claude/settings.json",
                ".claude/projects/p/memory/MEMORY.md",
                ".claude/projects/p/notes.md",
                ".claude.json",
                ".claude.json.backup",
                ".claude.json.backup.1733000000",
                ".codex",
                ".codex/auth.json",
                ".codex/sessions/2026/x.jsonl",
                ".gemini/oauth_creds.json",
                ".qwen/oauth_creds.json",
                ".cursor/mcp.json",
                ".config/cursor/auth.json",
                ".copilot/config.json",
                ".config/github-copilot/apps.json",
                ".omp/x",
                ".continue/config.yaml",
                ".aider.conf.yml",
                ".aider.chat.history.md",
                ".aider.oauth-keys.env",
                ".config/opencode/opencode.json",
                ".local/share/opencode/auth.json",
                ".config/amp/settings.json",
                ".local/share/amp/secrets.json",
                ".config/goose/config.yaml",
                ".codeium/config.json",
                ".kiro/settings/mcp.json",
                ".factory/auth.json",
                ".cline/data/secrets.json",
                ".mcp-auth/x/tokens.json",
                ".ollama/id_ed25519",
                ".ollama/id_ed25519.pub",
                ".huggingface/token",
                ".cache/huggingface/token",
                ".cache/huggingface/stored_tokens",
                ".docker/config.json",
                ".npmrc",
                ".yarnrc.yml",
                ".pypirc",
                ".netrc",
                "_netrc",
                ".git-credentials",
                ".config/git/credentials",
                ".cargo/credentials",
                ".cargo/credentials.toml",
                ".gem/credentials",
                ".m2/settings.xml",
                ".m2/settings-security.xml",
                ".gradle/gradle.properties",
                ".config/gcloud/application_default_credentials.json",
                ".azure/msal_token_cache.json",
                ".oci/config",
                ".terraform.d/credentials.tfrc.json",
                ".vault-token",
                ".password-store/x.gpg",
                ".config/op/config",
                ".op/config",
                ".config/containers/auth.json",
                ".config/glab-cli/config.yml",
                ".config/hub",
                ".config/rclone/rclone.conf",
                ".config/doctl/config.yaml",
                ".fly/config.yml",
                ".pgpass",
                ".my.cnf",
                ".boto",
                ".s3cfg",
                ".databrickscfg",
            ] {
                assert!(
                    l.is_protected(Path::new(&format!("{home}/{d}"))),
                    "{os} {d}"
                );
            }
            // Siblings that rules clean stay cleanable.
            for d in [
                ".ollama/models",
                ".docker/desktop",
                ".m2/repository",
                ".gradle/caches",
                ".cargo/registry/cache",
                ".npm/_cacache",
                ".cache/puppeteer",
                ".cache/huggingface/hub",
                ".claudeX",
                ".codexx",
            ] {
                assert!(
                    !l.is_protected(Path::new(&format!("{home}/{d}"))),
                    "{os} {d}"
                );
            }
            // Deleting the folder that holds them would delete them too.
            assert!(l.is_protected(Path::new(&format!("{home}/.cache/huggingface"))));
            assert!(l.is_protected(Path::new(&format!("{home}/.ollama"))));
        }
    }

    #[test]
    fn os_specific_agent_and_credential_paths() {
        let m = list(Os::Macos, "/Users/me");
        let support = "/Users/me/Library/Application Support";
        for p in [
            "com.openai.chat/conversations-v3/x.data",
            "Claude/claude_desktop_config.json",
            "Claude/Local Storage/leveldb/000003.log",
            "Cursor/User/globalStorage/state.vscdb",
            "github-copilot/hosts.json",
        ] {
            assert!(m.is_protected(Path::new(&format!("{support}/{p}"))), "{p}");
        }
        let w = win();
        for p in [
            "C:/Users/me/AppData/Roaming/Claude/config.json",
            "C:/Users/me/AppData/Roaming/Cursor/User/globalStorage/state.vscdb",
            "C:/Users/me/AppData/Roaming/github-copilot/hosts.json",
            "C:/Users/me/AppData/Local/github-copilot/apps.json",
            "C:/Users/me/AppData/Roaming/gcloud/credentials.db",
            "C:/Users/me/AppData/Roaming/terraform.d/credentials.tfrc.json",
            "C:/Users/me/AppData/Local/Packages/OpenAI.ChatGPT-Desktop_2p2nqsd0c76g0/LocalState/x",
            "C:/Users/me/.claude/.credentials.json",
            r"C:\Users\me\.codex\auth.json",
        ] {
            assert!(w.is_protected(Path::new(p)), "{p}");
        }
        assert!(!w.is_protected(Path::new(
            "C:/Users/me/AppData/Roaming/terraform.d/plugins/x"
        )));
        let l = lin();
        for p in [
            "/home/me/.config/Claude/config.json",
            "/home/me/.config/Cursor/User/globalStorage/state.vscdb",
            "/home/me/.config/github-copilot/hosts.json",
            "/home/me/.local/share/keyrings/login.keyring",
        ] {
            assert!(l.is_protected(Path::new(p)), "{p}");
        }
    }

    #[test]
    fn desktop_app_support_keeps_only_its_caches_cleanable() {
        for (os, support) in [
            (Os::Macos, "/Users/me/Library/Application Support"),
            (Os::Linux, "/home/me/.config"),
            (Os::Windows, "C:/Users/me/AppData/Roaming"),
        ] {
            let home = HOMES.iter().find(|(o, _)| *o == os).unwrap().1;
            let l = list(os, home);
            for app in ["Claude", "Cursor"] {
                for c in [
                    "Cache",
                    "Cache/Cache_Data/f_0001",
                    "Code Cache/js",
                    "GPUCache",
                    "DawnCache",
                    "CachedData/abc",
                    "CachedExtensionVSIXs/x.vsix",
                    "logs/20261201/main.log",
                ] {
                    let p = format!("{support}/{app}/{c}");
                    assert!(!l.is_protected(Path::new(&p)), "{os} {p}");
                }
                for c in [
                    "",
                    "Local Storage/leveldb/1.ldb",
                    "User/globalStorage/state.vscdb",
                    "Cache/../Local State",
                    "Partitions/x/Cookies",
                    // A key file inside a cache dir is still protected.
                    "Cache/session.pem",
                ] {
                    let p = format!("{support}/{app}/{c}");
                    assert!(l.is_protected(Path::new(&p)), "{os} {p}");
                }
            }
        }
    }

    #[test]
    fn secret_names_anywhere_on_every_os() {
        for (os, home) in HOMES {
            let l = list(os, home);
            for n in [
                "id_rsa",
                "id_rsa.pub",
                "id_dsa",
                "id_ecdsa",
                "id_ecdsa_sk",
                "id_ed25519",
                "id_ed25519.pub",
                "server.pem",
                "client.p12",
                "cert.pfx",
                "tls.key",
                "release.keystore",
                "debug.jks",
                "credentials.json",
                "auth.json",
                "token.json",
                ".netrc",
                "_netrc",
                ".git-credentials",
                ".pgpass",
            ] {
                for dir in [
                    "work/app",
                    "Library/Caches/tool",
                    ".cache/tool",
                    "Downloads",
                ] {
                    let p = format!("{home}/{dir}/{n}");
                    assert!(
                        matches!(l.check(Path::new(&p)), Some(ProtectedMatch::Name(_))),
                        "{os} {p}"
                    );
                }
                // A directory with such a name protects what is inside.
                assert!(l.is_protected(Path::new(&format!("{home}/x/{n}/inner"))));
            }
            for n in [
                "pem",
                "key",
                "notes.pem.txt",
                "authjson",
                "my_token.json",
                "id_rs",
            ] {
                let p = format!("{home}/work/app/{n}");
                assert!(!l.is_protected(Path::new(&p)), "{os} {p}");
            }
        }
        // Case follows the OS.
        assert!(mac().is_protected(Path::new("/Users/me/x/SERVER.PEM")));
        assert!(win().is_protected(Path::new("C:/Users/me/x/Auth.JSON")));
        assert!(!lin().is_protected(Path::new("/home/me/x/SERVER.PEM")));
    }

    #[test]
    fn secret_names_inside_dependency_stores_do_not_count() {
        for (os, home) in HOMES {
            let l = list(os, home);
            let cache = match os {
                Os::Macos => format!("{home}/Library/Caches/uv"),
                Os::Linux => format!("{home}/.cache/uv"),
                Os::Windows => format!("{home}/AppData/Local/uv/cache"),
            };
            for p in [
                "work/app/node_modules/ssh2/test/fixtures/id_rsa",
                "work/app/node_modules/public-encrypt/test/test_key.pem",
                "work/app/.venv/lib/python3.12/site-packages/certifi/cacert.pem",
                "work/app/.venv/Lib/site-packages/certifi/cacert.pem",
                "work/app/vendor/dist-packages/x/auth.json",
                ".cargo/registry/src/index.crates.io-1949cf8c6b5b557f/rsa-0.9.10/tests/key.pem",
                ".cargo/git/checkouts/rustls-abc/1234/test-ca/rsa/end.key",
                "go/pkg/mod/golang.org/x/crypto@v0.31.0/ssh/testdata/id_rsa",
                ".m2/repository/org/x/1.0/x.jks",
                ".gradle/caches/transforms-4/a/b/server.p12",
                ".bun/install/cache/x@1.0.0/test/key.pem",
                ".nuget/packages/x/1.0.0/test.pfx",
            ] {
                let p = format!("{home}/{p}");
                assert!(!l.is_protected(Path::new(&p)), "{os} {p}");
            }
            let wheel = format!("{cache}/archive-v0/abc/certifi/cacert.pem");
            assert!(!l.is_protected(Path::new(&wheel)), "{os} {wheel}");
            // `names` and `paths` still apply inside a store.
            for p in [
                "work/app/node_modules/x/.env",
                "work/app/node_modules/x/Cookies",
            ] {
                let p = format!("{home}/{p}");
                assert!(l.is_protected(Path::new(&p)), "{os} {p}");
            }
            // Only the part below the store is exempt, and only exact names.
            for p in [
                "keys/server.pem/node_modules/x",
                "work/node_modulesx/id_rsa",
                "work/my-site-packages/cert.pem",
                ".cargo/registryx/key.pem",
                ".cargo/server.key",
                "go/pkg/server.key",
            ] {
                let p = format!("{home}/{p}");
                assert!(l.is_protected(Path::new(&p)), "{os} {p}");
            }
        }
    }

    #[test]
    fn only_session_transcripts_are_exempt_inside_the_assistant_home() {
        for (os, home) in HOMES {
            let l = list(os, home);
            let p = format!("{home}/.claude/projects/-Users-me-wt");
            let session = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
            for cleanable in [
                format!("{p}/{session}.jsonl"),
                format!("{p}/{session}"),
                format!("{p}/{session}/subagents/agent-1.jsonl"),
            ] {
                assert_eq!(l.check(Path::new(&cleanable)), None, "{os} {cleanable}");
            }
            for kept in [
                format!("{home}/.claude"),
                format!("{home}/.claude/projects"),
                p.clone(),
                format!("{p}/memory"),
                format!("{p}/memory/MEMORY.md"),
                format!("{p}/notes.md"),
                // A key file inside a session folder is still protected.
                format!("{p}/{session}/tool-results/id_ed25519"),
                format!("{p}/{session}/.env"),
                format!("{home}/.claude/.credentials.json"),
                format!("{home}/.claude/settings.json"),
                format!("{home}/.claude/history.jsonl"),
                format!("{home}/.claude/plugins/x/{session}.jsonl"),
                format!("{home}/.claude/skills/s/SKILL.md"),
                format!("{home}/.claude/todos/{session}.jsonl"),
                format!("{home}/.claude.json"),
            ] {
                assert!(l.is_protected(Path::new(&kept)), "{os} {kept}");
            }
        }
    }

    #[test]
    fn exemptions_never_lift_user_paths_and_must_lie_inside_the_list() {
        let t = "/home/me/.claude/projects/a/0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0.jsonl";
        let mut l = lin();
        assert!(!l.is_protected(Path::new(t)));
        // A user exclusion of the folder holds although the list exempts it.
        l.add_path("/home/me/.claude/projects/a");
        assert!(l.is_protected(Path::new(t)));
        let mut l = lin();
        l.extend_from_user(
            "[common]\npaths = [\"{home}/.claude\"]",
            &vars_for(Os::Linux, "/home/me"),
        )
        .unwrap();
        assert!(l.is_protected(Path::new(t)));

        let vars = vars_for(Os::Linux, "/home/me");
        for bad in [
            "[common]\npaths = [\"{home}/.a\"]\nexempt_paths = [\"{home}/.b/x\"]",
            "[common]\npaths = [\"{home}/.a\"]\nexempt_paths = [\"{home}/.a\"]",
            "[common]\npaths = [\"{home}/.a\"]\nexempt_paths = [\"{home}/.a/../.b\"]",
        ] {
            assert!(ProtectedList::from_source(bad, &vars).is_err(), "{bad}");
        }
        let inside = "[common]\npaths = [\"{home}/.a\"]\nexempt_paths = [\"{home}/.a/x\"]";
        let ok = ProtectedList::from_source(inside, &vars).unwrap();
        assert!(!ok.is_protected(Path::new("/home/me/.a/x/y")));
        assert!(ok.is_protected(Path::new("/home/me/.a/z")));
        assert!(ok.is_protected(Path::new("/home/me/.a")));
    }
}
