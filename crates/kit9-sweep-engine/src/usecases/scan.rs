//! `scan`: read-only discovery of cleanable items.
//!
//! The scan resolves rule paths to candidates, then measures each candidate
//! on a small pool of worker threads, always through the [`FileSystem`] port
//! (never following links).
//!
//! * Protected paths never become items and are never descended into. An
//!   entry inside an item that matches the protected list is skipped, and the
//!   item is then not selected by default.
//! * A candidate held by a running process (open files, working directory, or
//!   a `<process>-<uid>` style name of a live process) is reported with
//!   `held_by`, is not selected and is not walked.
//! * `bytes_reclaimable` counts allocated blocks. A hardlinked file is
//!   counted once, and only if every link to it lies inside the item;
//!   otherwise deleting the item frees nothing for that file.
//! * `estimate` is set where the figure may be an upper or lower bound: on
//!   macOS (APFS clones and snapshots may share blocks), when the entry
//!   budget ran out, when part of the tree was unreadable, and for held items
//!   that were not walked.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use kit9_sweep_core::{Bytes, HeldBy, Item, ItemId, Os};
use kit9_sweep_rules::{ProtectedList, ProtectedMatch, RuleDef, Scope, glob};

use crate::ports::{EntryKind, FileSystem, PortError};
use crate::{Engine, EngineError};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScanScope {
    /// Global caches only.
    #[default]
    Global,
    /// Build output under `roots` only.
    Projects,
    All,
}

/// Limits that keep a scan bounded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanBudget {
    /// Maximum directory entries visited per item, and per project root while
    /// looking for build output. Beyond it the figure is marked `estimate`.
    pub max_entries: u64,
    /// Worker threads measuring items (at least 1).
    pub threads: usize,
}

impl Default for ScanBudget {
    fn default() -> Self {
        Self {
            max_entries: 5_000_000,
            threads: 4,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanRequest {
    pub scope: ScanScope,
    /// Project roots for the `projects` scope.
    pub roots: Vec<PathBuf>,
}

impl Engine {
    /// Scans without modifying anything. Protected paths never become items;
    /// held directories are reported with `held_by` and not selected.
    /// Items come back sorted by path.
    pub fn scan(&self, request: &ScanRequest) -> Result<Vec<Item>, EngineError> {
        self.scan_with(request, ScanBudget::default())
    }

    /// [`Engine::scan`] with explicit limits.
    pub fn scan_with(
        &self,
        request: &ScanRequest,
        budget: ScanBudget,
    ) -> Result<Vec<Item>, EngineError> {
        let ports = self.ports();
        let mut protected = ProtectedList::embedded(self.vars())?;
        protected.add_path(ports.state.state_dir());
        let ctx = Ctx {
            fs: ports.fs.as_ref(),
            os: self.os(),
            protected: &protected,
            live: live_names(self),
            budget,
        };

        let mut candidates: BTreeMap<PathBuf, &RuleDef> = BTreeMap::new();
        let global = matches!(request.scope, ScanScope::Global | ScanScope::All);
        let projects = matches!(request.scope, ScanScope::Projects | ScanScope::All);
        if global {
            for rule in self.rules().for_os(self.os()) {
                if rule.scope != Scope::Global {
                    continue;
                }
                for template in rule.expand_paths(self.vars()).unwrap_or_default() {
                    for path in ctx.resolve_wildcards(&template) {
                        candidates.entry(path).or_insert(rule);
                    }
                }
            }
        }
        if projects {
            let rules: Vec<&RuleDef> = self
                .rules()
                .all()
                .iter()
                .filter(|r| r.scope == Scope::Projects)
                .collect();
            for root in &request.roots {
                for (path, rule) in ctx.find_project_dirs(root, &rules) {
                    candidates.entry(path).or_insert(rule);
                }
            }
        }

        let candidates: Vec<(PathBuf, &RuleDef)> = candidates.into_iter().collect();
        let next = AtomicUsize::new(0);
        let found: Mutex<Vec<(usize, Item)>> = Mutex::new(Vec::new());
        let workers = budget.threads.clamp(1, candidates.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((path, rule)) = candidates.get(i) else {
                            break;
                        };
                        if let Some(item) = ctx.measure(self, path, rule) {
                            found.lock().unwrap().push((i, item));
                        }
                    }
                });
            }
        });
        let mut items = found.into_inner().unwrap();
        items.sort_by_key(|(i, _)| *i);
        Ok(items.into_iter().map(|(_, item)| item).collect())
    }
}

fn live_names(engine: &Engine) -> BTreeSet<String> {
    engine
        .ports()
        .process
        .live_processes()
        .unwrap_or_default()
        .into_iter()
        .map(|p| p.name.to_lowercase())
        .collect()
}

struct Ctx<'a> {
    fs: &'a dyn FileSystem,
    os: Os,
    protected: &'a ProtectedList,
    live: BTreeSet<String>,
    budget: ScanBudget,
}

/// Result of walking one candidate.
#[derive(Default)]
struct Walked {
    logical: u64,
    reclaimable: u64,
    partial: bool,
    skipped_protected: bool,
}

struct Links {
    seen: u64,
    nlink: u64,
    allocated: u64,
}

impl Ctx<'_> {
    fn case_insensitive(&self) -> bool {
        matches!(self.os, Os::Macos | Os::Windows)
    }

    /// Expands `*` components of a template path by listing directories.
    /// Links are never followed, so a link cannot stand in for a component.
    fn resolve_wildcards(&self, template: &Path) -> Vec<PathBuf> {
        let mut paths = vec![PathBuf::new()];
        for comp in template.components() {
            let name = comp.as_os_str().to_string_lossy();
            if !name.contains('*') {
                for p in &mut paths {
                    p.push(comp);
                }
                continue;
            }
            let mut next = Vec::new();
            for base in &paths {
                let Ok(entries) = self.fs.read_dir(base) else {
                    continue;
                };
                for e in entries {
                    let file = e.path.file_name().map(|n| n.to_string_lossy());
                    if e.meta.kind != EntryKind::Link
                        && file.is_some_and(|f| glob::matches(&name, &f, self.case_insensitive()))
                    {
                        next.push(e.path);
                    }
                }
            }
            paths = next;
        }
        paths
    }

    /// Finds directories named like a project rule's `dir_names` under
    /// `root`. Matches are not descended into; links, protected paths and
    /// live-process directories are skipped.
    fn find_project_dirs<'r>(
        &self,
        root: &Path,
        rules: &[&'r RuleDef],
    ) -> Vec<(PathBuf, &'r RuleDef)> {
        let mut out = Vec::new();
        let mut stack = vec![root.to_owned()];
        let mut visited = 0u64;
        while let Some(dir) = stack.pop() {
            let Ok(entries) = self.fs.read_dir(&dir) else {
                continue;
            };
            for e in entries {
                visited += 1;
                if visited > self.budget.max_entries {
                    return out;
                }
                if e.meta.kind != EntryKind::Dir {
                    continue;
                }
                let name = e
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let rule = rules.iter().copied().find(|r| {
                    r.dir_names
                        .iter()
                        .any(|d| glob::matches(d, &name, self.case_insensitive()))
                });
                if let Some(rule) = rule {
                    out.push((e.path, rule));
                    continue;
                }
                let skip = matches!(
                    self.protected.check(&e.path),
                    Some(ProtectedMatch::Name(_) | ProtectedMatch::Inside(_))
                );
                if !skip && self.live_holder(&e.path).is_none() {
                    stack.push(e.path);
                }
            }
        }
        out
    }

    /// A directory named `<process>-<digits>` (or `_`) of a live process is
    /// treated as held by it.
    fn live_holder(&self, path: &Path) -> Option<HeldBy> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        let (stem, digits) = name.rsplit_once(['-', '_'])?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        self.live.contains(stem).then(|| HeldBy {
            pid: 0,
            name: stem.to_owned(),
        })
    }

    fn measure(&self, engine: &Engine, path: &Path, rule: &RuleDef) -> Option<Item> {
        let path_str = path.to_str()?;
        if self.protected.is_protected(path) {
            return None;
        }
        let meta = self.fs.symlink_metadata(path).ok()?;
        if meta.kind == EntryKind::Link {
            return None;
        }

        let mut held = engine.ports().process.holders(path).unwrap_or_default();
        if let Some(h) = self.live_holder(path) {
            if !held.contains(&h) {
                held.push(h);
            }
        }

        let estimate_os = self.os == Os::Macos;
        let (bytes, selected_ok) = if held.is_empty() {
            let w = self.walk(path, meta.kind, meta.allocated, meta.identity.size);
            (
                Bytes {
                    bytes_logical: w.logical,
                    bytes_reclaimable: w.reclaimable,
                    estimate: estimate_os || w.partial,
                },
                !w.skipped_protected,
            )
        } else {
            // Held: never descend; sizes unknown.
            (
                Bytes {
                    estimate: true,
                    ..Bytes::ZERO
                },
                false,
            )
        };
        Some(Item {
            id: ItemId::from_path(path_str),
            path: path_str.to_owned(),
            category: rule.category,
            risk: rule.risk,
            rule: rule.id.clone(),
            bytes,
            reason_key: rule.reason_key.clone(),
            cost_key: rule.cost_key.clone(),
            selected: held.is_empty() && selected_ok && rule.risk.auto_selectable(),
            held_by: held,
            identity: Some(meta.identity),
        })
    }

    fn walk(&self, root: &Path, kind: EntryKind, allocated: u64, size: u64) -> Walked {
        let mut w = Walked::default();
        let mut links: HashMap<(u64, u64), Links> = HashMap::new();
        match kind {
            EntryKind::Dir => {
                w.reclaimable += allocated;
                self.walk_dir(root, &mut w, &mut links);
            }
            EntryKind::File => {
                // The root itself: single file; link count from its metadata.
                if let Ok(m) = self.fs.symlink_metadata(root) {
                    w.logical += size;
                    record(&mut w, &mut links, &m);
                }
            }
            _ => w.reclaimable += allocated,
        }
        for l in links.values() {
            // Freed only when every link lies inside the item.
            if l.seen >= l.nlink {
                w.reclaimable += l.allocated;
            }
        }
        w
    }

    fn walk_dir(&self, root: &Path, w: &mut Walked, links: &mut HashMap<(u64, u64), Links>) {
        let mut stack = vec![root.to_owned()];
        let mut visited = 0u64;
        while let Some(dir) = stack.pop() {
            let entries = match self.fs.read_dir(&dir) {
                Ok(e) => e,
                Err(PortError::IsLink(_)) => continue,
                Err(_) => {
                    w.partial = true;
                    continue;
                }
            };
            for e in entries {
                visited += 1;
                if visited > self.budget.max_entries {
                    w.partial = true;
                    return;
                }
                if self.protected.check(&e.path).is_some_and(|m| {
                    matches!(m, ProtectedMatch::Name(_) | ProtectedMatch::Inside(_))
                }) {
                    w.skipped_protected = true;
                    continue;
                }
                match e.meta.kind {
                    EntryKind::Link => {}
                    EntryKind::Dir => {
                        w.reclaimable += e.meta.allocated;
                        stack.push(e.path);
                    }
                    EntryKind::File => {
                        w.logical += e.meta.identity.size;
                        record(w, links, &e.meta);
                    }
                    EntryKind::Other => w.reclaimable += e.meta.allocated,
                }
            }
        }
    }
}

fn record(w: &mut Walked, links: &mut HashMap<(u64, u64), Links>, m: &crate::ports::FsMeta) {
    let id = m.identity;
    if id.nlink <= 1 {
        w.reclaimable += m.allocated;
        return;
    }
    let entry = links.entry((id.device, id.inode)).or_insert(Links {
        seen: 0,
        nlink: id.nlink,
        allocated: m.allocated,
    });
    entry.seen += 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWorld;
    use kit9_sweep_core::RuleId;

    fn global() -> ScanRequest {
        ScanRequest::default()
    }

    #[test]
    fn measures_a_global_rule_and_skips_links() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        w.fs.add_file("/home/u/.cache/go-build/sub/b", 10);
        w.fs.add_link("/home/u/.cache/go-build/ln");
        let items = w.engine.scan(&global()).unwrap();
        assert_eq!(items.len(), 1);
        let it = &items[0];
        assert_eq!(it.rule, RuleId::new("go.build-cache").unwrap());
        assert_eq!(it.bytes.bytes_logical, 5010);
        assert_eq!(it.bytes.bytes_reclaimable, 12288);
        assert!(it.selected);
        assert!(!it.bytes.estimate);
    }

    #[test]
    fn hardlinks_shared_outside_free_nothing() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.local/share/pnpm/store/x", 4096);
        w.fs.add_file("/home/u/.local/share/pnpm/store/own", 4096);
        w.fs.add_file("/proj/node_modules/x", 4096);
        // Link the project file to the store file.
        w.fs.add_hardlink("/proj/node_modules/x2", "/home/u/.local/share/pnpm/store/x");
        let items = w.engine.scan(&global()).unwrap();
        let store = items
            .iter()
            .find(|i| i.rule.as_str() == "node.pnpm-store")
            .unwrap();
        assert_eq!(store.bytes.bytes_logical, 8192);
        assert_eq!(store.bytes.bytes_reclaimable, 4096, "only `own` is freed");
    }

    #[test]
    fn hardlinks_all_inside_count_once() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 4096);
        w.fs.add_hardlink("/home/u/.cache/go-build/b", "/home/u/.cache/go-build/a");
        let items = w.engine.scan(&global()).unwrap();
        assert_eq!(items[0].bytes.bytes_logical, 8192);
        assert_eq!(items[0].bytes.bytes_reclaimable, 4096);
    }

    #[test]
    fn held_items_are_not_walked_or_selected() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 4096);
        w.process.hold("/home/u/.cache/go-build/a", 7, "go");
        let items = w.engine.scan(&global()).unwrap();
        assert_eq!(items.len(), 1);
        assert!(!items[0].selected);
        assert_eq!(items[0].held_by.len(), 1);
        assert_eq!(items[0].bytes.bytes_logical, 0);
        assert!(items[0].bytes.estimate);
    }

    #[test]
    fn budget_marks_estimate() {
        let w = FakeWorld::new();
        for i in 0..10 {
            w.fs.add_file(format!("/home/u/.cache/go-build/f{i}"), 10);
        }
        let budget = ScanBudget {
            max_entries: 3,
            threads: 1,
        };
        let items = w.engine.scan_with(&global(), budget).unwrap();
        assert!(items[0].bytes.estimate);
    }
}
