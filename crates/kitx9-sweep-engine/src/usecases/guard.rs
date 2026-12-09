//! The policy check every item passes: the hard protected list plus the
//! held-path rules.
//!
//! A path is refused when it is on the protected list (built-in, the state
//! directory, user additions, the exclusions in the user's settings), when a running process holds anything at or
//! under it, or when it is a temp directory named `<process>-<id>` whose
//! process is alive. The check runs at scan, at plan and again at apply.
//! It fails closed: if the process list cannot be read, the caller must
//! treat the path as held.

use std::path::{Path, PathBuf};

use kitx9_sweep_core::HeldBy;
use kitx9_sweep_rules::{ProtectedList, ProtectedMatch, Var};

use crate::ports::{PortResult, ProcessProbe};
use crate::{Engine, EngineError};

/// Why a path must not be touched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardVerdict {
    /// On the hard protected list.
    Protected(ProtectedMatch),
    /// A running process holds an open file or working directory in it.
    Held(Vec<HeldBy>),
    /// A temp directory named `<process>-<id>` whose process is alive.
    HeldTempDir(HeldBy),
}

impl GuardVerdict {
    /// Message key for the reason shown to the user (see `protect.*` in the
    /// message catalogs).
    pub const fn reason_key(&self) -> &'static str {
        match self {
            GuardVerdict::Protected(ProtectedMatch::Name(_)) => "protect.name",
            GuardVerdict::Protected(ProtectedMatch::Inside(_)) => "protect.inside",
            GuardVerdict::Protected(ProtectedMatch::Contains(_)) => "protect.contains",
            GuardVerdict::Held(_) => "protect.held",
            GuardVerdict::HeldTempDir(_) => "protect.held_temp_dir",
        }
    }
}

/// Protected list plus held-path detection for one engine.
#[derive(Debug, Clone)]
pub struct Guard {
    list: ProtectedList,
    temp: Option<PathBuf>,
    case_insensitive: bool,
}

impl Guard {
    pub fn new(list: ProtectedList, temp: Option<PathBuf>, case_insensitive: bool) -> Self {
        Self {
            list,
            temp,
            case_insensitive,
        }
    }

    pub fn list(&self) -> &ProtectedList {
        &self.list
    }

    /// Checks `path`. `Ok(None)` means nothing forbids touching it.
    pub fn check(&self, path: &Path, probe: &dyn ProcessProbe) -> PortResult<Option<GuardVerdict>> {
        if let Some(m) = self.list.check(path) {
            return Ok(Some(GuardVerdict::Protected(m)));
        }
        if let Some(holder) = self.live_temp_owner(path, probe)? {
            return Ok(Some(GuardVerdict::HeldTempDir(holder)));
        }
        let holders = probe.holders(path)?;
        if !holders.is_empty() {
            return Ok(Some(GuardVerdict::Held(holders)));
        }
        Ok(None)
    }

    /// Whether a scan must not look at `path` while walking or searching:
    /// the entry is protected by name or lies inside a protected path, or it
    /// is a live process's temp directory. `Contains` is not a reason to
    /// skip: the entry is merely an ancestor of something protected.
    /// Fails closed: an unreadable process list skips temp-shaped entries.
    pub fn skips_entry(&self, path: &Path, probe: &dyn ProcessProbe) -> bool {
        matches!(
            self.list.check(path),
            Some(ProtectedMatch::Name(_) | ProtectedMatch::Inside(_))
        ) || self
            .live_temp_owner(path, probe)
            .map_or(true, |h| h.is_some())
    }

    /// Whether `path` is protected by name or lies inside a protected path.
    pub fn protects_entry(&self, path: &Path) -> bool {
        matches!(
            self.list.check(path),
            Some(ProtectedMatch::Name(_) | ProtectedMatch::Inside(_))
        )
    }

    /// For a path under the temp directory, finds a component named
    /// `<name>-<digits>` where a live process is called `<name>`.
    fn live_temp_owner(&self, path: &Path, probe: &dyn ProcessProbe) -> PortResult<Option<HeldBy>> {
        let Some(temp) = &self.temp else {
            return Ok(None);
        };
        let rel = relative_components(temp, path, self.case_insensitive);
        let candidates: Vec<&str> = rel.iter().filter_map(|c| id_suffixed(c)).collect();
        if candidates.is_empty() {
            return Ok(None);
        }
        for p in probe.live_processes()? {
            let name = p.name.strip_suffix(".exe").unwrap_or(&p.name);
            let hit = candidates.iter().any(|c| {
                if self.case_insensitive {
                    c.eq_ignore_ascii_case(name)
                } else {
                    *c == name
                }
            });
            if hit {
                return Ok(Some(HeldBy {
                    pid: p.pid,
                    name: p.name,
                }));
            }
        }
        Ok(None)
    }
}

/// `name` of a component shaped `<name>-<digits>`.
fn id_suffixed(component: &str) -> Option<&str> {
    let (name, id) = component.rsplit_once('-')?;
    (!name.is_empty() && !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())).then_some(name)
}

/// Components of `path` below `root`, empty when `path` is not under it.
/// Both are normalised the way the protected list does (no `..` tricks).
fn relative_components(root: &Path, path: &Path, ci: bool) -> Vec<String> {
    let (r, p) = (normal(root), normal(path));
    let same = |a: &String, b: &String| {
        if ci {
            a.to_lowercase() == b.to_lowercase()
        } else {
            a == b
        }
    };
    if r.len() <= p.len() && r.iter().zip(&p).all(|(a, b)| same(a, b)) {
        p[r.len()..].to_vec()
    } else {
        vec![]
    }
}

/// Lexical normalisation: resolves `.` and `..`, drops empty components.
fn normal(path: &Path) -> Vec<String> {
    let text = path.to_string_lossy();
    let mut out: Vec<String> = Vec::new();
    for part in text.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            c => out.push(c.to_owned()),
        }
    }
    out
}

impl Engine {
    /// Builds the guard: the embedded protected list for this OS, the state
    /// directory, and the additions from user rule files. User files can
    /// only add entries.
    pub fn guard(&self, state_dir: &Path, user_rules: &[&str]) -> Result<Guard, EngineError> {
        let mut list = ProtectedList::embedded(self.vars())?;
        list.add_path(state_dir);
        for src in user_rules {
            list.extend_from_user(src, self.vars())?;
        }
        let ci = self.os().case_insensitive();
        Ok(Guard::new(list, self.vars().get(Var::Temp).cloned(), ci))
    }

    /// The guard every scan, plan and apply uses: [`Engine::guard`] for the
    /// store's state directory, plus every exclusion in the user's settings
    /// as a protected path. Exclusions only add. Settings that cannot be read
    /// or do not validate are an error, never an empty list: dropping an
    /// exclusion silently would expose what the user asked to keep.
    pub fn active_guard(&self) -> Result<Guard, EngineError> {
        let settings = self.settings()?;
        let mut guard = self.guard(&self.ports().state.state_dir(), &[])?;
        for path in settings.exclusions {
            guard.list.add_path(path);
        }
        Ok(guard)
    }

    /// Runs the policy check for one path with this engine's process probe.
    pub fn guard_check(
        &self,
        guard: &Guard,
        path: &Path,
    ) -> Result<Option<GuardVerdict>, EngineError> {
        Ok(guard.check(path, self.ports().process.as_ref())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWorld;

    fn guard(w: &FakeWorld) -> Guard {
        w.engine
            .guard(Path::new("/home/u/.local/state/kitx9-sweep"), &[])
            .unwrap()
    }

    fn check(w: &FakeWorld, g: &Guard, p: &str) -> Option<GuardVerdict> {
        w.engine.guard_check(g, Path::new(p)).unwrap()
    }

    #[test]
    fn protected_paths_are_refused_with_a_reason_key() {
        let w = FakeWorld::new();
        let g = guard(&w);
        let v = check(&w, &g, "/home/u/.ssh/id_ed25519").unwrap();
        assert!(matches!(v, GuardVerdict::Protected(_)));
        assert_eq!(v.reason_key(), "protect.inside");
        assert_eq!(
            check(&w, &g, "/home/u/p/.env.local").unwrap().reason_key(),
            "protect.name"
        );
        assert_eq!(
            check(&w, &g, "/home/u/.config").unwrap().reason_key(),
            "protect.contains"
        );
        assert!(check(&w, &g, "/home/u/.cache/go-build").is_none());
    }

    #[test]
    fn state_dir_is_protected_even_through_dot_dot() {
        let w = FakeWorld::new();
        let g = guard(&w);
        for p in [
            "/home/u/.local/state/kitx9-sweep/plans/p1.json",
            "/home/u/.local/state/kitx9-sweep/audit.jsonl",
            "/home/u/.local/state/kitx9-sweep/",
            "/home/u/.cache/../.local/state/kitx9-sweep/runs",
        ] {
            assert!(check(&w, &g, p).is_some(), "{p}");
        }
    }

    #[test]
    fn user_rules_add_and_never_remove() {
        let w = FakeWorld::new();
        let g = w
            .engine
            .guard(
                Path::new("/s"),
                &["[common]\nnames = [\"private.db\"]\npaths = [\"{home}/keep\"]"],
            )
            .unwrap();
        assert!(check(&w, &g, "/home/u/keep/x").is_some());
        assert!(check(&w, &g, "/home/u/a/private.db").is_some());
        assert!(check(&w, &g, "/home/u/.ssh").is_some());
        for bad in [
            "[common]\nallow = [\"{home}/.ssh\"]",
            "[common]\ncache_dirs = [\"x\"]",
        ] {
            assert!(w.engine.guard(Path::new("/s"), &[bad]).is_err(), "{bad}");
        }
    }

    #[test]
    fn held_by_process_is_refused() {
        let w = FakeWorld::new();
        let g = guard(&w);
        w.process.hold("/home/u/.cache/foo/lock", 42, "foo");
        let v = check(&w, &g, "/home/u/.cache/foo").unwrap();
        assert!(matches!(&v, GuardVerdict::Held(h) if h[0].pid == 42));
        assert_eq!(v.reason_key(), "protect.held");
        assert!(check(&w, &g, "/home/u/.cache/bar").is_none());
    }

    #[test]
    fn temp_dir_of_a_live_process_counts_as_held() {
        let w = FakeWorld::new();
        let g = guard(&w);
        w.process.add_process(7, "myapp");
        let v = check(&w, &g, "/tmp/myapp-1000/sock").unwrap();
        assert_eq!(v.reason_key(), "protect.held_temp_dir");
        assert!(matches!(&v, GuardVerdict::HeldTempDir(h) if h.pid == 7));
        // Case, `..` and trailing separators do not help on any host.
        assert!(check(&w, &g, "/tmp/x/../myapp-1000/").is_some());
        assert!(check(&w, &g, "/tmp/myapp-1000").is_some());
    }

    #[test]
    fn temp_dir_heuristic_needs_a_live_owner_and_a_numeric_id() {
        let w = FakeWorld::new();
        let g = guard(&w);
        w.process.add_process(7, "myapp");
        // Owner not running.
        assert!(check(&w, &g, "/tmp/other-1000").is_none());
        // Not `<name>-<digits>`.
        assert!(check(&w, &g, "/tmp/myapp").is_none());
        assert!(check(&w, &g, "/tmp/myapp-abc").is_none());
        assert!(check(&w, &g, "/tmp/myapp-").is_none());
        // Not under the temp directory.
        assert!(check(&w, &g, "/var/data/myapp-1000").is_none());
        assert!(check(&w, &g, "/tmpx/myapp-1000").is_none());
        // `..` out of the temp dir is not under it either.
        assert!(check(&w, &g, "/tmp/../var/myapp-1000").is_none());
    }

    #[test]
    fn dead_owner_is_no_longer_held() {
        let w = FakeWorld::new();
        let g = guard(&w);
        assert!(check(&w, &g, "/tmp/myapp-1000").is_none());
        w.process.add_process(9, "myapp");
        assert!(check(&w, &g, "/tmp/myapp-1000").is_some());
    }

    #[test]
    fn exclusions_add_to_the_protected_list_and_never_remove() {
        use kitx9_sweep_core::UserSettings;

        let w = FakeWorld::new();
        w.engine
            .set_settings(UserSettings {
                exclusions: vec!["/home/u/.cache/keep".into()],
                ..UserSettings::default()
            })
            .unwrap();
        let g = w.engine.active_guard().unwrap();
        let v = check(&w, &g, "/home/u/.cache/keep/a.bin").unwrap();
        assert_eq!(v.reason_key(), "protect.inside");
        assert!(check(&w, &g, "/home/u/.cache/../.cache/keep").is_some());
        // An ancestor of an exclusion is refused too: taking it would take
        // the excluded path with it.
        assert_eq!(
            check(&w, &g, "/home/u/.cache").unwrap().reason_key(),
            "protect.contains"
        );
        // Siblings stay cleanable; built-ins stay protected.
        assert!(check(&w, &g, "/home/u/.cache/go-build").is_none());
        assert!(check(&w, &g, "/home/u/.ssh/id_ed25519").is_some());
    }

    #[test]
    fn unreadable_settings_fail_closed() {
        let w = FakeWorld::new();
        w.state.set_settings_unreadable();
        assert!(w.engine.active_guard().is_err());
    }

    #[test]
    fn windows_process_names_drop_exe() {
        assert_eq!(id_suffixed("foo-123"), Some("foo"));
        assert_eq!(id_suffixed("a-b-9"), Some("a-b"));
        assert_eq!(id_suffixed("-9"), None);
    }
}
