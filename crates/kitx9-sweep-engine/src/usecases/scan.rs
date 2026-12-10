//! `scan`: read-only discovery of cleanable items.
//!
//! The scan resolves rule paths to candidates, then measures each candidate
//! on a small pool of worker threads, always through the [`FileSystem`] port
//! (never following links).
//!
//! * Every protected, held and live-temp-dir decision comes from the
//!   [`Guard`]. Protected paths never become items and are never descended
//!   into. An entry inside an item that is protected by name or location is
//!   skipped, and the item is then not selected by default.
//! * A candidate the guard reports as held (open files, working directory,
//!   or a `<process>-<uid>` temp dir of a live process) is reported with
//!   `held_by`, is not selected and is not walked. If the process list cannot
//!   be read the candidate is treated as held.
//! * A rule with `min_age_days` selects an item only when the newest mtime
//!   under it is older than the limit. A younger item is listed, not
//!   selected, and carries the cost key [`MIN_AGE_KEY`] in place of the
//!   rule's cost text so the reason is visible.
//! * A `native_only` rule's directory (a container VM disk image) does not
//!   shrink when the tool prunes inside it, so its measured size is kept as
//!   `bytes_logical` only. `bytes_reclaimable` comes from the tool's own
//!   `system df` RECLAIMABLE column when it can be read within 5 seconds,
//!   otherwise it is 0. Either way the figure is an estimate and the item
//!   carries the cost key [`NATIVE_ONLY_KEY`]. With several paths for one
//!   rule, only the first path carries the tool's figure.
//! * `bytes_reclaimable` counts allocated blocks. A hardlinked file is
//!   counted once, and only if every link to it lies inside the item;
//!   otherwise deleting the item frees nothing for that file.
//! * A project rule matches a directory named in its `dir_names` only when
//!   one of its `markers` (such as `Cargo.toml` for `target`) exists beside
//!   it. The walk never descends into a match, a hidden VCS directory, a
//!   protected path or a link, and the marker is checked again before apply.
//! * `estimate` is set where the figure may be an upper or lower bound: on
//!   macOS (APFS clones and snapshots may share blocks), when the entry
//!   budget ran out, when part of the tree was unreadable, and for held items
//!   that were not walked.
//! * A global rule with a `[rule.condition]` lists only the entries that
//!   pass it (see `kitx9_sweep_rules::format`); the condition is checked
//!   once per folder, with bounded reads, and again before apply. For
//!   `recorded_path_missing` the rule's `min_age_days` also covers the
//!   newest record file in the entry's folder.
//! * A scan stops early when its [`CancelToken`] is cancelled: the token is
//!   checked between locations and for every directory walked, and the scan
//!   then returns [`EngineError::Cancelled`] instead of a partial result.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use kitx9_sweep_core::{Bytes, HeldBy, Item, ItemId, Os, RuleId, Timestamp};
use kitx9_sweep_rules::{RuleDef, Scope, glob};

use crate::ports::{EntryKind, FileSystem, PortError, ProcessProbe, ToolInvocation};
use crate::usecases::condition::Conditions;
use crate::usecases::guard::{Guard, GuardVerdict};
use crate::{Engine, EngineError};

/// Cost key set on items kept unselected because they are newer than the
/// rule's `min_age_days`.
pub const MIN_AGE_KEY: &str = "scan.not_selected.min_age";

/// Cost key set on `native_only` items: the disk image needs compaction.
pub const NATIVE_ONLY_KEY: &str = "scan.native_only.compaction";

const TOOL_TIMEOUT_MS: u64 = 5_000;

/// Parses a `system df` table and sums its RECLAIMABLE column. Returns `None`
/// on anything unexpected.
pub(crate) fn parse_system_df(out: &str) -> Option<u64> {
    let mut total = 0u64;
    let mut rows = 0;
    for line in out.lines().skip(1).filter(|l| !l.trim().is_empty()) {
        let line = match line.rfind('(') {
            Some(i) if line.trim_end().ends_with(')') => &line[..i],
            _ => line,
        };
        total = total.saturating_add(parse_size(line.split_whitespace().last()?)?);
        rows += 1;
    }
    (rows > 0).then_some(total)
}

fn parse_size(token: &str) -> Option<u64> {
    let split = token.find(|c: char| c.is_ascii_alphabetic())?;
    let (num, unit) = token.split_at(split);
    let n: f64 = num
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n >= 0.0)?;
    let mult: f64 = match unit.to_ascii_lowercase().as_str() {
        "b" => 1.0,
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1048576.0,
        "gib" => 1073741824.0,
        "tib" => 1099511627776.0,
        _ => return None,
    };
    Some((n * mult) as u64)
}

const DAY_MS: i64 = 86_400_000;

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

/// One location checked during a scan, reported by
/// [`Engine::scan_with_progress`] once per candidate path (including paths
/// that turned out not to exist), in increasing `done` order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScanStep<'a> {
    /// Locations checked so far, this one included.
    pub done: usize,
    /// Locations this scan checks.
    pub total: usize,
    /// The rule the location belongs to.
    pub rule: &'a RuleId,
    pub path: &'a Path,
    /// Every location this scan checks, with its rule, in the order the
    /// scan takes them.
    pub planned: &'a [(&'a RuleId, &'a Path)],
    /// Reclaimable bytes found so far. Nested items are not yet deducted,
    /// so it can be a little above the final total.
    pub found_bytes: u64,
}

/// Stops a running scan. Clones share one flag, so a surface keeps a clone
/// and cancels from another thread while the scan runs.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    /// Asks every scan holding this token to stop. It cannot be undone.
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The scans of one engine (and its clones) that may save: each started
/// [`Engine::scan_and_save_with_progress`] takes the next generation, and
/// only the newest generation saves.
#[derive(Debug, Default)]
pub(crate) struct ScanSlot {
    pub(crate) generation: u64,
    /// The token of the newest scan, while it runs.
    pub(crate) current: Option<CancelToken>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanRequest {
    pub scope: ScanScope,
    /// Project roots for the `projects` scope.
    pub roots: Vec<PathBuf>,
}

impl Engine {
    /// Asks a container tool for its reclaimable total; `None` when the tool
    /// is missing, fails, times out or prints something unexpected.
    fn tool_reclaimable(&self, program: &str) -> Option<u64> {
        let out = self
            .ports()
            .tools
            .run(&ToolInvocation {
                program: program.to_owned(),
                args: vec!["system".to_owned(), "df".to_owned()],
                timeout_ms: TOOL_TIMEOUT_MS,
            })
            .ok()?;
        (out.exit_status == 0).then(|| parse_system_df(&out.stdout))?
    }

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
        self.scan_with_progress(request, budget, &CancelToken::new(), &|_| {})
    }

    /// [`Engine::scan_with`], calling `on_step` after each location is
    /// checked. Calls are serialized, so `done` only grows.
    ///
    /// `cancel` is checked between locations and for every directory walked;
    /// once it is cancelled the scan stops and returns
    /// [`EngineError::Cancelled`].
    pub fn scan_with_progress(
        &self,
        request: &ScanRequest,
        budget: ScanBudget,
        cancel: &CancelToken,
        on_step: &(dyn Fn(&ScanStep<'_>) + Sync),
    ) -> Result<Vec<Item>, EngineError> {
        let ports = self.ports();
        let guard = self.active_guard()?;
        let ctx = Ctx {
            fs: ports.fs.as_ref(),
            probe: ports.process.as_ref(),
            os: self.os(),
            guard: &guard,
            budget,
            now: ports.clock.now(),
            cancel,
        };

        let mut candidates: BTreeMap<PathBuf, &RuleDef> = BTreeMap::new();
        // Extra age floors from rule conditions, by candidate path.
        let mut floors: HashMap<PathBuf, i64> = HashMap::new();
        let conditions = Conditions::new(ports.fs.as_ref(), self.os(), self.vars());
        let global = matches!(request.scope, ScanScope::Global | ScanScope::All);
        let projects = matches!(request.scope, ScanScope::Projects | ScanScope::All);
        if global {
            for rule in self.rules().for_os(self.os()) {
                if rule.scope != Scope::Global {
                    continue;
                }
                for template in rule.expand_paths(self.vars()).unwrap_or_default() {
                    for path in ctx.resolve_wildcards(&template) {
                        if cancel.is_cancelled() {
                            return Err(EngineError::Cancelled);
                        }
                        let Entry::Vacant(slot) = candidates.entry(path) else {
                            continue;
                        };
                        let Some(passed) = conditions.check(rule, slot.key()) else {
                            continue;
                        };
                        if let Some(floor) = passed.newest_ms {
                            floors.insert(slot.key().clone(), floor);
                        }
                        slot.insert(rule);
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
                if cancel.is_cancelled() {
                    break;
                }
                for (path, rule) in ctx.find_project_dirs(root, &rules) {
                    candidates.entry(path).or_insert(rule);
                }
            }
        }

        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let candidates: Vec<(PathBuf, &RuleDef)> = candidates.into_iter().collect();
        // One `system df` per native-only rule; the first path carries it.
        let mut native: HashMap<usize, Option<u64>> = HashMap::new();
        let mut asked: HashMap<&str, Option<u64>> = HashMap::new();
        for (i, (_, rule)) in candidates.iter().enumerate() {
            let Some(n) = rule.native.as_ref().filter(|n| n.native_only) else {
                continue;
            };
            if cancel.is_cancelled() {
                return Err(EngineError::Cancelled);
            }
            if !asked.contains_key(rule.id.as_str()) {
                let figure = self.tool_reclaimable(&n.program);
                asked.insert(rule.id.as_str(), figure);
                native.insert(i, figure);
            } else {
                native.insert(i, Some(0));
            }
        }
        let next = AtomicUsize::new(0);
        let found: Mutex<Vec<(usize, Item)>> = Mutex::new(Vec::new());
        // (locations done, bytes found); held while `on_step` runs.
        let progress: Mutex<(usize, u64)> = Mutex::new((0, 0));
        let total = candidates.len();
        let planned: Vec<(&RuleId, &Path)> = candidates
            .iter()
            .map(|(path, rule)| (&rule.id, path.as_path()))
            .collect();
        let workers = budget.threads.clamp(1, candidates.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        if cancel.is_cancelled() {
                            break;
                        }
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some((path, rule)) = candidates.get(i) else {
                            break;
                        };
                        let measured = ctx.measure(
                            path,
                            rule,
                            native.get(&i).copied(),
                            floors.get(path).copied(),
                        );
                        if cancel.is_cancelled() {
                            // The walk may have stopped part way.
                            break;
                        }
                        let bytes = measured
                            .as_ref()
                            .map_or(0, |item| item.bytes.bytes_reclaimable);
                        if let Some(item) = measured {
                            found.lock().unwrap().push((i, item));
                        }
                        let mut p = progress.lock().unwrap();
                        p.0 += 1;
                        p.1 = p.1.saturating_add(bytes);
                        on_step(&ScanStep {
                            done: p.0,
                            total,
                            rule: &rule.id,
                            path,
                            planned: &planned,
                            found_bytes: p.1,
                        });
                    }
                });
            }
        });
        if cancel.is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let mut items = found.into_inner().unwrap();
        items.sort_by_key(|(i, _)| *i);
        let items: Vec<Item> = items.into_iter().map(|(_, item)| item).collect();
        Ok(dedup_nested(self.os(), items, |rule| {
            self.rules()
                .get(rule)
                .is_some_and(|r| r.native.as_ref().is_some_and(|n| n.native_only))
        }))
    }
}

/// Path components used to compare paths: separators are `/` (and `\\` on
/// Windows), empty and `.` parts are dropped, and case is folded on Windows
/// and macOS. Never a plain string prefix test.
fn components(os: Os, path: &str) -> Vec<String> {
    let ci = os.case_insensitive();
    path.split(|c| c == '/' || (os == Os::Windows && c == '\\'))
        .filter(|p| !p.is_empty() && *p != ".")
        .map(|p| if ci { p.to_lowercase() } else { p.to_owned() })
        .collect()
}

/// True when `descendant` lies strictly inside `ancestor`, compared by
/// component (`/a/bc` is not inside `/a/b`).
pub(crate) fn is_inside(os: Os, ancestor: &str, descendant: &str) -> bool {
    let a = components(os, ancestor);
    let d = components(os, descendant);
    d.len() > a.len() && d[..a.len()] == a[..]
}

/// Resolves overlapping items so each byte is counted once.
///
/// When one item's path is an ancestor of another's, the descendant (the more
/// specific rule's item) is kept as is and the ancestor shrinks by the
/// descendant's bytes. Only the outermost descendants are subtracted, so a
/// chain `A > B > C` takes `B`'s original bytes (which include `C`) out of `A`
/// once. An ancestor with no file data left, that is neither held nor a
/// native-only item, is dropped. Held ancestors are never walked, so they
/// have nothing to subtract. For a native-only ancestor (`is_native`), only
/// `bytes_logical` shrinks: its reclaimable figure is the tool's own.
pub(crate) fn dedup_nested(
    os: Os,
    items: Vec<Item>,
    is_native: impl Fn(&RuleId) -> bool,
) -> Vec<Item> {
    let originals: Vec<Bytes> = items.iter().map(|i| i.bytes).collect();
    let comps: Vec<Vec<String>> = items.iter().map(|i| components(os, &i.path)).collect();
    let inside = |a: usize, d: usize| {
        comps[d].len() > comps[a].len() && comps[d][..comps[a].len()] == comps[a][..]
    };
    let mut out = Vec::with_capacity(items.len());
    for (a, mut item) in items.into_iter().enumerate() {
        let nested: Vec<usize> = (0..comps.len()).filter(|&d| inside(a, d)).collect();
        if !nested.is_empty() && item.held_by.is_empty() {
            let native = is_native(&item.rule);
            for &d in &nested {
                // Skip descendants that sit inside another descendant.
                if nested.iter().any(|&m| m != d && inside(m, d)) {
                    continue;
                }
                let b = originals[d];
                item.bytes.bytes_logical = item.bytes.bytes_logical.saturating_sub(b.bytes_logical);
                if !native {
                    item.bytes.bytes_reclaimable = item
                        .bytes
                        .bytes_reclaimable
                        .saturating_sub(b.bytes_reclaimable);
                }
            }
            if item.bytes.bytes_logical == 0 && !native {
                continue;
            }
        }
        debug_assert!(
            item.bytes.bytes_logical <= originals[a].bytes_logical
                && item.bytes.bytes_reclaimable <= originals[a].bytes_reclaimable,
            "dedup must never grow an item"
        );
        out.push(item);
    }
    out
}

struct Ctx<'a> {
    fs: &'a dyn FileSystem,
    probe: &'a dyn ProcessProbe,
    os: Os,
    guard: &'a Guard,
    budget: ScanBudget,
    now: Timestamp,
    cancel: &'a CancelToken,
}

/// Result of walking one candidate.
#[derive(Default)]
struct Walked {
    logical: u64,
    reclaimable: u64,
    partial: bool,
    skipped_protected: bool,
    /// Newest mtime (unix ms) of the item and everything under it.
    newest: i64,
}

struct Links {
    seen: u64,
    nlink: u64,
    allocated: u64,
}

impl Ctx<'_> {
    fn case_insensitive(&self) -> bool {
        self.os.case_insensitive()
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
    /// `root` that have one of the rule's `markers` beside them (a `target`
    /// with no `Cargo.toml` next to it is never a candidate). Matches are not
    /// descended into, so a project nested inside a matched directory is
    /// never counted twice; links, hidden VCS directories, protected paths
    /// and live-process directories are skipped.
    fn find_project_dirs<'r>(
        &self,
        root: &Path,
        rules: &[&'r RuleDef],
    ) -> Vec<(PathBuf, &'r RuleDef)> {
        let ci = self.case_insensitive();
        let mut out = Vec::new();
        let mut stack = vec![root.to_owned()];
        let mut visited = 0u64;
        while let Some(dir) = stack.pop() {
            if self.cancel.is_cancelled() {
                return out;
            }
            let Ok(entries) = self.fs.read_dir(&dir) else {
                continue;
            };
            let names: Vec<String> = entries.iter().map(|e| entry_name(&e.path)).collect();
            for (e, name) in entries.into_iter().zip(&names) {
                visited += 1;
                if visited > self.budget.max_entries {
                    return out;
                }
                if e.meta.kind != EntryKind::Dir || is_vcs_dir(name, ci) {
                    continue;
                }
                let rule = rules.iter().copied().find(|r| {
                    project_dir_name(r, name, ci)
                        && has_marker(r, names.iter().map(String::as_str), ci)
                });
                if let Some(rule) = rule {
                    out.push((e.path, rule));
                    continue;
                }
                if !self.guard.skips_entry(&e.path, self.probe) {
                    stack.push(e.path);
                }
            }
        }
        out
    }

    /// Measures one candidate. `floor` is a modification time (unix ms)
    /// the rule's `min_age_days` must respect besides the item's own, from
    /// its rule condition.
    fn measure(
        &self,
        path: &Path,
        rule: &RuleDef,
        native: Option<Option<u64>>,
        floor: Option<i64>,
    ) -> Option<Item> {
        let path_str = path.to_str()?;
        let held = match self.guard.check(path, self.probe) {
            Ok(None) => Vec::new(),
            Ok(Some(GuardVerdict::Protected(_))) => return None,
            Ok(Some(GuardVerdict::Held(h))) => h,
            Ok(Some(GuardVerdict::HeldTempDir(h))) => vec![h],
            // Fail closed: unknown holders count as held.
            Err(_) => vec![HeldBy {
                pid: 0,
                name: "unknown".to_owned(),
            }],
        };
        let meta = self.fs.symlink_metadata(path).ok()?;
        if meta.kind == EntryKind::Link {
            return None;
        }

        let estimate_os = self.os == Os::Macos;
        let mut newest = meta.identity.mtime.unix_ms().max(floor.unwrap_or(i64::MIN));
        let (bytes, contains_protected) = if held.is_empty() {
            let w = self.walk(path, meta.kind, meta.allocated, meta.identity.size);
            newest = newest.max(w.newest);
            (
                Bytes {
                    bytes_logical: w.logical,
                    bytes_reclaimable: w.reclaimable,
                    estimate: estimate_os || w.partial,
                },
                w.skipped_protected,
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
        let bytes = match native {
            Some(figure) if held.is_empty() => Bytes {
                bytes_reclaimable: figure.unwrap_or(0),
                estimate: true,
                ..bytes
            },
            _ => bytes,
        };
        let too_young = rule.min_age_days.is_some_and(|days| {
            newest > self.now.unix_ms().saturating_sub(i64::from(days) * DAY_MS)
        });
        let cost_key = if too_young && held.is_empty() {
            Some(MIN_AGE_KEY.to_owned())
        } else if native.is_some() && held.is_empty() {
            Some(NATIVE_ONLY_KEY.to_owned())
        } else {
            rule.cost_key.clone()
        };
        Some(Item {
            id: ItemId::from_path(path_str),
            path: path_str.to_owned(),
            category: rule.category,
            risk: rule.risk,
            rule: rule.id.clone(),
            bytes,
            reason_key: rule.reason_key.clone(),
            cost_key,
            selected: held.is_empty()
                && !contains_protected
                && !too_young
                && rule.risk.auto_selectable(),
            held_by: held,
            contains_protected,
            last_used_ms: (rule.scope == Scope::Projects).then_some(newest),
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
            if self.cancel.is_cancelled() {
                w.partial = true;
                return;
            }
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
                if self.guard.protects_entry(&e.path) {
                    w.skipped_protected = true;
                    continue;
                }
                w.newest = w.newest.max(e.meta.identity.mtime.unix_ms());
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

/// Whether `path` is absolute for `os`, without asking the host: plans
/// name paths of the OS they were made on.
pub(crate) fn is_absolute_for(os: Os, path: &str) -> bool {
    match os {
        Os::Windows => {
            let b = path.as_bytes();
            (b.len() >= 3
                && b[0].is_ascii_alphabetic()
                && b[1] == b':'
                && matches!(b[2], b'\\' | b'/'))
                || path.starts_with("\\\\")
        }
        _ => path.starts_with('/'),
    }
}

/// Why a plan item is not one its rule would produce now, for the
/// auto-approve re-derivation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NotFromRule {
    pub path: String,
}

impl Engine {
    /// Whether `rule` targets `path` on this OS, by the scanner's own
    /// matching: a global rule's expanded template, component by component
    /// (`*` by the scanner's glob, case folded where the OS folds case), or
    /// for a project rule an absolute path whose last component is one of
    /// its `dir_names`. Pure: no file system access.
    pub(crate) fn rule_targets_path(&self, rule: &RuleDef, path: &str) -> bool {
        let os = self.os();
        if !rule.applies_to(os) || !is_absolute_for(os, path) {
            return false;
        }
        let ci = os.case_insensitive();
        let got = components(os, path);
        match rule.scope {
            Scope::Global => rule
                .expand_paths(self.vars())
                .unwrap_or_default()
                .iter()
                .any(|template| {
                    let want = components(os, &template.to_string_lossy());
                    want.len() == got.len()
                        && want.iter().zip(&got).all(|(w, g)| {
                            if w.contains('*') {
                                glob::matches(w, g, ci)
                            } else {
                                w == g
                            }
                        })
                }),
            Scope::Projects => got
                .last()
                .is_some_and(|name| project_dir_name(rule, name, ci)),
        }
    }

    /// Re-derives every item of a plan from a fresh look at the file system
    /// through its rule, as a scan would find it now, and returns the items
    /// that differ. An item differs when its rule does not resolve to its
    /// path now (wildcards listed without following links, or a project
    /// directory that is missing, a link or without any of its rule's
    /// markers beside it), when the fresh measurement is
    /// protected, held, inside its rule's minimum age, contains something
    /// protected or another rule's path, names another object, or is larger
    /// than the plan says, or when any rule field (category, risk, reason)
    /// differs, or when it overlaps an earlier item. Used when the
    /// auto-approve policy, not a human, approves.
    pub(crate) fn items_not_from_rules(
        &self,
        items: &[&Item],
    ) -> Result<Vec<NotFromRule>, EngineError> {
        let ports = self.ports();
        let guard = self.active_guard()?;
        let never = CancelToken::new();
        let ctx = Ctx {
            fs: ports.fs.as_ref(),
            probe: ports.process.as_ref(),
            os: self.os(),
            guard: &guard,
            budget: ScanBudget::default(),
            now: ports.clock.now(),
            cancel: &never,
        };
        let os = self.os();
        let conditions = Conditions::new(ports.fs.as_ref(), os, self.vars());
        // Every global candidate as the scanner resolves it now, to find
        // items that would contain another rule's item.
        let mut global: Vec<PathBuf> = Vec::new();
        for rule in self.rules().for_os(os) {
            if rule.scope != Scope::Global {
                continue;
            }
            for template in rule.expand_paths(self.vars()).unwrap_or_default() {
                global.extend(ctx.resolve_wildcards(&template).into_iter().filter(|p| {
                    ctx.fs
                        .symlink_metadata(p)
                        .is_ok_and(|m| m.kind != EntryKind::Link)
                }));
            }
        }
        let mut native_figures: HashMap<&str, Option<u64>> = HashMap::new();
        let mut differ = Vec::new();
        for (i, item) in items.iter().enumerate() {
            // A scan never reports one directory twice or one inside another.
            let overlaps = items[..i].iter().any(|o| {
                same_components(os, &o.path, &item.path)
                    || is_inside(os, &o.path, &item.path)
                    || is_inside(os, &item.path, &o.path)
            });
            let fresh =
                !overlaps && self.rederive(&ctx, &conditions, item, &global, &mut native_figures);
            if !fresh {
                differ.push(NotFromRule {
                    path: item.path.clone(),
                });
            }
        }
        Ok(differ)
    }

    fn rederive<'r>(
        &'r self,
        ctx: &Ctx<'_>,
        conditions: &Conditions<'_>,
        item: &Item,
        global: &[PathBuf],
        native_figures: &mut HashMap<&'r str, Option<u64>>,
    ) -> bool {
        let os = self.os();
        let Some(rule) = self.rules().get(&item.rule) else {
            return false;
        };
        if !self.rule_targets_path(rule, &item.path) {
            return false;
        }
        // The rule must resolve to this very path now.
        let path = Path::new(&item.path);
        let resolved = match rule.scope {
            Scope::Global => rule
                .expand_paths(self.vars())
                .unwrap_or_default()
                .iter()
                .flat_map(|t| ctx.resolve_wildcards(t))
                .any(|p| {
                    p.to_str()
                        .is_some_and(|p| same_components(os, p, &item.path))
                }),
            Scope::Projects => {
                ctx.fs
                    .symlink_metadata(path)
                    .is_ok_and(|m| m.kind == EntryKind::Dir)
                    && has_marker_on_disk(ctx.fs, os.case_insensitive(), rule, path)
            }
        };
        if !resolved {
            return false;
        }
        // The rule's condition must hold for it now.
        let Some(passed) = conditions.check(rule, path) else {
            return false;
        };
        let native_only = rule.native.as_ref().filter(|n| n.native_only);
        let native = native_only.map(|n| {
            *native_figures
                .entry(rule.id.as_str())
                .or_insert_with(|| self.tool_reclaimable(&n.program))
        });
        let Some(fresh) = ctx.measure(path, rule, native, passed.newest_ms) else {
            // Protected, a link, or gone.
            return false;
        };
        let contains_other = global
            .iter()
            .any(|g| g.to_str().is_some_and(|g| is_inside(os, &item.path, g)));
        let same_object = match (&item.identity, &fresh.identity) {
            (Some(a), Some(b)) => a.same_object(b),
            _ => false,
        };
        let within = |fresh: u64, planned: u64| fresh <= planned;
        fresh.held_by.is_empty()
            && !fresh.contains_protected
            && fresh.cost_key.as_deref() != Some(MIN_AGE_KEY)
            && !contains_other
            && same_object
            && fresh.rule == item.rule
            && fresh.category == item.category
            && fresh.risk == item.risk
            && fresh.reason_key == item.reason_key
            && within(fresh.bytes.bytes_logical, item.bytes.bytes_logical)
            && (native_only.is_some()
                || within(fresh.bytes.bytes_reclaimable, item.bytes.bytes_reclaimable))
    }
}

/// Directories of version control systems: never walked for projects.
const VCS_DIRS: &[&str] = &[".git", ".hg", ".svn", ".bzr", ".jj"];

fn is_vcs_dir(name: &str, ci: bool) -> bool {
    VCS_DIRS.iter().any(|v| glob::matches(v, name, ci))
}

fn entry_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Whether `name` is one of a project rule's `dir_names`.
fn project_dir_name(rule: &RuleDef, name: &str, ci: bool) -> bool {
    rule.dir_names.iter().any(|d| glob::matches(d, name, ci))
}

/// Whether one of `rule`'s markers is among `siblings` (entry names of the
/// matched directory's parent). Markers are plain names, compared with the
/// OS's case rule. A rule without markers never matches.
fn has_marker<'a>(
    rule: &RuleDef,
    siblings: impl Iterator<Item = &'a str> + Clone,
    ci: bool,
) -> bool {
    rule.markers.iter().any(|m| {
        siblings.clone().any(|s| {
            if ci {
                s.to_lowercase() == m.to_lowercase()
            } else {
                s == m
            }
        })
    })
}

/// [`has_marker`] for `path` as it is on disk now, listing its parent
/// through the port (links are listed, never followed). Fails closed.
pub(crate) fn has_marker_on_disk(
    fs: &dyn FileSystem,
    ci: bool,
    rule: &RuleDef,
    path: &Path,
) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let Ok(entries) = fs.read_dir(parent) else {
        return false;
    };
    let names: Vec<String> = entries.iter().map(|e| entry_name(&e.path)).collect();
    has_marker(rule, names.iter().map(String::as_str), ci)
}

/// Whether `a` and `b` name the same path, compared by component with the
/// OS's case rule.
pub(crate) fn same_components(os: Os, a: &str, b: &str) -> bool {
    components(os, a) == components(os, b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeWorld;
    use kitx9_sweep_core::RuleId;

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
    fn progress_reports_every_location_in_order() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        let steps: Mutex<Vec<(usize, usize, String, u64)>> = Mutex::new(Vec::new());
        let planned: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());
        let paths: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
        let items = w
            .engine
            .scan_with_progress(
                &global(),
                ScanBudget {
                    threads: 4,
                    ..ScanBudget::default()
                },
                &CancelToken::new(),
                &|s: &ScanStep<'_>| {
                    *planned.lock().unwrap() = s
                        .planned
                        .iter()
                        .map(|(rule, path)| (rule.as_str().to_owned(), path.to_path_buf()))
                        .collect();
                    paths.lock().unwrap().push(s.path.to_path_buf());
                    steps.lock().unwrap().push((
                        s.done,
                        s.total,
                        s.rule.as_str().to_owned(),
                        s.found_bytes,
                    ))
                },
            )
            .unwrap();
        let steps = steps.into_inner().unwrap();
        let total = steps[0].1;
        assert_eq!(steps.len(), total, "one step per location");
        assert!(total >= w.engine.rules().for_os(w.engine.os()).count());
        for (n, step) in steps.iter().enumerate() {
            assert_eq!(step.0, n + 1, "done only grows");
            assert_eq!(step.1, total);
        }
        assert!(steps.iter().any(|s| s.2 == "go.build-cache"));
        // `planned` names every location up front: the same ones, once each.
        let mut planned: Vec<PathBuf> = planned
            .into_inner()
            .unwrap()
            .into_iter()
            .map(|(_, path)| path)
            .collect();
        let mut paths = paths.into_inner().unwrap();
        planned.sort();
        paths.sort();
        assert_eq!(planned, paths);
        let last = steps.last().unwrap();
        assert_eq!(
            last.3,
            items.iter().map(|i| i.bytes.bytes_reclaimable).sum::<u64>()
        );
        // The same scan without progress finds the same items.
        assert_eq!(w.engine.scan(&global()).unwrap(), items);
    }

    /// One worker, so steps arrive one location at a time.
    fn one_thread() -> ScanBudget {
        ScanBudget {
            threads: 1,
            ..ScanBudget::default()
        }
    }

    #[test]
    fn a_cancelled_token_stops_the_walk_inside_an_item() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a/b/c", 5000);
        let guard = w.engine.guard(Path::new("/state"), &[]).unwrap();
        let cancel = CancelToken::new();
        cancel.cancel();
        let ctx = Ctx {
            fs: w.fs.as_ref(),
            probe: w.process.as_ref(),
            os: w.engine.os(),
            guard: &guard,
            budget: one_thread(),
            now: w.engine.now(),
            cancel: &cancel,
        };
        let walked = ctx.walk(Path::new("/home/u/.cache/go-build"), EntryKind::Dir, 0, 0);
        assert!(walked.partial);
        assert_eq!(walked.logical, 0, "no directory was read");
    }

    #[test]
    fn a_cancelled_scan_stops_and_returns_cancelled() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        let cancel = CancelToken::new();
        cancel.cancel();
        let steps = AtomicUsize::new(0);
        let out = w
            .engine
            .scan_with_progress(&global(), one_thread(), &cancel, &|_| {
                steps.fetch_add(1, Ordering::Relaxed);
            });
        assert!(matches!(out, Err(EngineError::Cancelled)));
        assert_eq!(steps.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn cancel_mid_scan_returns_quickly_and_keeps_the_previous_scan() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        w.engine.scan_and_save(&global()).unwrap();
        let before = w.engine.latest_scan().unwrap().unwrap();

        w.fs.add_file("/home/u/.cache/go-build/b", 7000);
        let cancel = CancelToken::new();
        let steps = Mutex::new(Vec::new());
        let out = w
            .engine
            .scan_and_save_with_progress(&global(), &cancel, &|s: &ScanStep<'_>| {
                steps.lock().unwrap().push((s.done, s.total));
                cancel.cancel();
            });
        assert!(matches!(out, Err(EngineError::Cancelled)));
        let steps = steps.into_inner().unwrap();
        let total = steps[0].1;
        assert!(total > 1);
        assert!(
            steps.len() <= ScanBudget::default().threads,
            "each worker stops after its current location: {steps:?}"
        );
        assert_eq!(w.engine.latest_scan().unwrap().unwrap(), before);
    }

    #[test]
    fn cancel_scan_stops_the_running_saving_scan() {
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        w.engine.scan_and_save(&global()).unwrap();
        let before = w.engine.latest_scan().unwrap().unwrap();
        w.fs.add_file("/home/u/.cache/go-build/b", 7000);
        // A clone, as each desktop command holds one.
        let other = w.engine.clone();
        let out = w
            .engine
            .scan_and_save_with_progress(&global(), &CancelToken::new(), &|_| other.cancel_scan());
        assert!(matches!(out, Err(EngineError::Cancelled)));
        assert_eq!(w.engine.latest_scan().unwrap().unwrap(), before);
        // Nothing runs now: cancelling is a no-op and the next scan saves.
        w.engine.cancel_scan();
        let items = w.engine.scan_and_save(&global()).unwrap();
        assert_eq!(w.engine.latest_scan().unwrap().unwrap().items, items);
        assert_ne!(items, before.items);
    }

    #[test]
    fn of_two_overlapping_scans_only_the_last_started_is_saved() {
        use std::sync::Barrier;
        let w = FakeWorld::new();
        w.fs.add_file("/home/u/.cache/go-build/a", 5000);
        let started = Barrier::new(2);
        let newer_done = Barrier::new(2);
        let first_step = AtomicBool::new(true);
        let older = w.engine.clone();
        let (older_out, newer_items) = std::thread::scope(|s| {
            let older_scan = s.spawn(|| {
                older.scan_and_save_with_progress(&global(), &CancelToken::new(), &|_| {
                    if first_step.swap(false, Ordering::Relaxed) {
                        started.wait();
                        newer_done.wait();
                    }
                })
            });
            started.wait();
            // The older scan is paused mid-way; the newer one starts, runs
            // and saves while it waits.
            w.fs.add_file("/home/u/.cache/go-build/b", 7000);
            let newer = w.engine.scan_and_save(&global()).unwrap();
            newer_done.wait();
            (older_scan.join().unwrap(), newer)
        });
        assert!(matches!(older_out, Err(EngineError::Cancelled)));
        let latest = w.engine.latest_scan().unwrap().unwrap();
        assert_eq!(latest.items, newer_items);
        assert!(
            newer_items.iter().any(|i| i.bytes.bytes_logical == 12_000),
            "the newer scan saw both files"
        );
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
    fn live_temp_dir_is_held_and_not_selected() {
        use kitx9_sweep_rules::RuleSet;
        let rules = RuleSet::from_sources([(
            "t.toml",
            r#"
[[rule]]
id = "test.temp-uid"
category = "other"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
[rule.paths]
linux = ["{temp}/*-1000"]
"#,
        )])
        .unwrap();
        let base = FakeWorld::new();
        let w = FakeWorld::with(base.engine.vars().clone(), rules);
        w.fs.add_file("/tmp/myapp-1000/sock", 4096);
        w.fs.add_file("/tmp/dead-1000/f", 4096);
        w.process.add_process(7, "myapp");
        let items = w.engine.scan(&global()).unwrap();
        assert_eq!(items.len(), 2);
        let live = items.iter().find(|i| i.path == "/tmp/myapp-1000").unwrap();
        assert!(!live.selected);
        assert_eq!(live.held_by.len(), 1);
        assert_eq!(live.held_by[0].pid, 7);
        assert_eq!(live.bytes.bytes_logical, 0, "held items are not walked");
        let dead = items.iter().find(|i| i.path == "/tmp/dead-1000").unwrap();
        assert!(dead.selected);
        assert!(dead.held_by.is_empty());
    }

    #[test]
    fn min_age_selects_only_old_items() {
        use kitx9_sweep_rules::RuleSet;
        let rules = RuleSet::from_sources([(
            "t.toml",
            r#"
[[rule]]
id = "test.old-temp"
category = "temp"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
min_age_days = 7
[rule.paths]
linux = ["/tmp/aged"]
"#,
        )])
        .unwrap();
        let base = FakeWorld::new();
        let w = FakeWorld::with(base.engine.vars().clone(), rules);
        w.fs.add_file("/tmp/aged/f", 10);
        let now = crate::ports::Clock::now(w.clock.as_ref()).unix_ms();
        w.fs.set_mtime("/tmp/aged/f", Timestamp::from_unix_ms(now - 2 * DAY_MS));
        w.fs.set_mtime("/tmp/aged", Timestamp::from_unix_ms(now - 2 * DAY_MS));
        let items = w.engine.scan(&global()).unwrap();
        assert!(!items[0].selected);
        assert_eq!(items[0].cost_key.as_deref(), Some(MIN_AGE_KEY));

        w.fs.set_mtime("/tmp/aged/f", Timestamp::from_unix_ms(now - 9 * DAY_MS));
        w.fs.set_mtime("/tmp/aged", Timestamp::from_unix_ms(now - 9 * DAY_MS));
        let items = w.engine.scan(&global()).unwrap();
        assert!(items[0].selected);
    }

    #[test]
    fn old_installers_are_never_ticked_and_respect_min_age() {
        let w = FakeWorld::new();
        let now = crate::ports::Clock::now(w.clock.as_ref()).unix_ms();
        for (path, age_days) in [
            ("/home/u/Downloads/young.dmg", 10),
            ("/home/u/Downloads/old.dmg", 40),
            ("/home/u/Downloads/old.AppImage", 40),
            ("/home/u/Downloads/notes.txt", 400),
        ] {
            w.fs.add_file(path, 4096);
            w.fs.set_mtime(path, Timestamp::from_unix_ms(now - age_days * DAY_MS));
        }
        let items = w.engine.scan(&global()).unwrap();
        let find = |p: &str| items.iter().find(|i| i.path == p).unwrap();

        let young = find("/home/u/Downloads/young.dmg");
        assert_eq!(young.rule.as_str(), "downloads.old-installers");
        assert_eq!(young.category, kitx9_sweep_core::Category::Downloads);
        assert_eq!(young.risk, kitx9_sweep_core::Risk::UserData);
        assert!(!young.selected);
        assert_eq!(young.cost_key.as_deref(), Some(MIN_AGE_KEY));

        // Old enough to be eligible, but user data is never ticked by default.
        let old = find("/home/u/Downloads/old.dmg");
        assert_eq!(old.risk, kitx9_sweep_core::Risk::UserData);
        assert!(!old.selected);
        assert_ne!(old.cost_key.as_deref(), Some(MIN_AGE_KEY));
        assert!(!find("/home/u/Downloads/old.AppImage").selected);

        assert!(
            items
                .iter()
                .all(|i| i.path != "/home/u/Downloads/notes.txt"),
            "only installer patterns match"
        );
    }

    #[test]
    fn macos_user_temp_is_age_gated() {
        let w = FakeWorld::macos();
        let now = crate::ports::Clock::now(w.clock.as_ref()).unix_ms();
        for (path, age_days) in [("/tmp/young/f", 2), ("/tmp/stale/f", 20)] {
            w.fs.add_file(path, 4096);
            let dir = path.trim_end_matches("/f");
            for p in [path, dir] {
                w.fs.set_mtime(p, Timestamp::from_unix_ms(now - age_days * DAY_MS));
            }
        }
        let items = w.engine.scan(&global()).unwrap();
        let find = |p: &str| {
            items
                .iter()
                .find(|i| i.rule.as_str() == "temp.macos-user-temp" && i.path == p)
                .unwrap()
        };
        assert!(!find("/tmp/young").selected);
        assert!(find("/tmp/stale").selected);
    }

    fn container_world() -> FakeWorld {
        use kitx9_sweep_rules::RuleSet;
        let rules = RuleSet::from_sources([(
            "t.toml",
            r#"
[[rule]]
id = "test.vm"
category = "containers"
risk = "redownload"
scope = "global"
reason_key = "rule.test.reason"
[rule.paths]
linux = ["/vm/disk"]
[rule.native]
program = "podman"
args = ["system", "prune", "-f"]
native_only = true
"#,
        )])
        .unwrap();
        let w = FakeWorld::with(FakeWorld::new().engine.vars().clone(), rules);
        w.fs.add_file("/vm/disk/image", 8192);
        w
    }

    fn project_world() -> FakeWorld {
        use kitx9_sweep_rules::RuleSet;
        let rules = RuleSet::from_sources([(
            "t.toml",
            r#"
[[rule]]
id = "rust.target"
category = "rust"
risk = "regenerable"
scope = "projects"
reason_key = "rule.test.reason"
dir_names = ["target"]
markers = ["Cargo.toml"]

[[rule]]
id = "node.modules"
category = "node"
risk = "redownload"
scope = "projects"
reason_key = "rule.test.reason"
dir_names = ["node_modules"]
markers = ["package.json"]
"#,
        )])
        .unwrap();
        FakeWorld::with(FakeWorld::new().engine.vars().clone(), rules)
    }

    fn projects(root: &str) -> ScanRequest {
        ScanRequest {
            scope: ScanScope::Projects,
            roots: vec![PathBuf::from(root)],
        }
    }

    fn paths(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.path.as_str()).collect()
    }

    #[test]
    fn project_dir_with_marker_is_a_candidate() {
        let w = project_world();
        w.fs.add_file("/p/app/Cargo.toml", 100);
        w.fs.add_file("/p/app/target/debug/app", 5000);
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert_eq!(paths(&items), ["/p/app/target"]);
        assert_eq!(items[0].rule, RuleId::new("rust.target").unwrap());
        assert_eq!(items[0].bytes.bytes_logical, 5000);
    }

    #[test]
    fn project_items_report_when_the_project_was_last_used() {
        let w = project_world();
        w.fs.add_file("/p/app/Cargo.toml", 100);
        w.fs.add_file("/p/app/target/debug/app", 5000);
        let now = crate::ports::Clock::now(w.clock.as_ref()).unix_ms();
        let used = now - 40 * DAY_MS;
        for path in [
            "/p/app/target",
            "/p/app/target/debug",
            "/p/app/target/debug/app",
        ] {
            w.fs.set_mtime(path, Timestamp::from_unix_ms(used));
        }
        // The newest file under the folder decides, not the folder itself.
        w.fs.set_mtime(
            "/p/app/target/debug/app",
            Timestamp::from_unix_ms(used + DAY_MS),
        );
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert_eq!(items[0].last_used_ms, Some(used + DAY_MS));
        // Global items carry no such figure.
        let global_world = FakeWorld::new();
        global_world.fs.add_file("/home/u/.cache/go-build/a", 10);
        let items = global_world.engine.scan(&global()).unwrap();
        assert!(items.iter().all(|i| i.last_used_ms.is_none()));
    }

    #[test]
    fn project_dir_without_marker_is_never_a_candidate() {
        let w = project_world();
        // A `target` with no `Cargo.toml` beside it, and one whose only
        // `Cargo.toml` is inside it rather than next to it.
        w.fs.add_file("/p/notes/target/draft.txt", 5000);
        w.fs.add_file("/p/other/target/Cargo.toml", 10);
        // The other rule's marker does not count.
        w.fs.add_file("/p/web/package.json", 10);
        w.fs.add_file("/p/web/target/x", 10);
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert!(items.is_empty(), "{:?}", paths(&items));
    }

    #[test]
    fn nested_project_inside_node_modules_is_not_counted_twice() {
        let w = project_world();
        w.fs.add_file("/p/web/package.json", 10);
        w.fs.add_file("/p/web/node_modules/dep/package.json", 10);
        w.fs.add_file("/p/web/node_modules/dep/node_modules/inner/index.js", 1000);
        w.fs.add_file("/p/web/node_modules/dep/Cargo.toml", 10);
        w.fs.add_file("/p/web/node_modules/dep/target/lib", 2000);
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert_eq!(paths(&items), ["/p/web/node_modules"]);
        assert_eq!(items[0].bytes.bytes_logical, 3020);
    }

    #[test]
    fn project_walk_skips_vcs_dirs_links_and_protected_paths() {
        let w = project_world();
        w.fs.add_file("/p/repo/.git/Cargo.toml", 10);
        w.fs.add_file("/p/repo/.git/target/x", 10);
        w.fs.add_file("/p/repo/.git/sub/Cargo.toml", 10);
        w.fs.add_file("/p/repo/.git/sub/target/x", 10);
        w.fs.add_file("/p/Cargo.toml", 10);
        w.fs.add_link("/p/target");
        w.fs.add_file("/p/secrets/.env/Cargo.toml", 10);
        w.fs.add_file("/p/secrets/.env/target/x", 10);
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert!(items.is_empty(), "{:?}", paths(&items));
    }

    #[test]
    fn marker_is_checked_again_before_apply() {
        use kitx9_sweep_core::run::SkipReason;
        use kitx9_sweep_core::{Approval, ApprovedBy, Plan, PlanAction, PlanItem, RunOutcome};

        use crate::ports::{Clock, StateStore};

        let w = project_world();
        w.fs.add_file("/p/app/Cargo.toml", 100);
        w.fs.add_file("/p/app/target/debug/app", 5000);
        let items = w.engine.scan(&projects("/p")).unwrap();
        assert_eq!(items.len(), 1);
        let refs: Vec<&Item> = items.iter().collect();
        assert!(w.engine.items_not_from_rules(&refs).unwrap().is_empty());

        // The project around the build output goes away after planning.
        w.fs.remove_tree(Path::new("/p/app/Cargo.toml"));
        let differ = w.engine.items_not_from_rules(&refs).unwrap();
        assert_eq!(differ.len(), 1);

        let now = w.clock.now();
        let plan = Plan::new(
            Os::Linux,
            now,
            items
                .into_iter()
                .map(|item| PlanItem {
                    item,
                    action: PlanAction::Trash,
                })
                .collect(),
        );
        w.state
            .save_approval(&Approval::new(
                plan.plan_hash.clone(),
                ApprovedBy::Tty,
                now,
                now.plus_hours(1),
            ))
            .unwrap();
        let report = w.engine.apply_plan(&plan).unwrap();
        assert!(matches!(
            report.skipped[0].outcome,
            RunOutcome::Skipped {
                reason: SkipReason::Changed
            }
        ));
        assert!(w.trash.tickets().is_empty());
        assert!(w.fs.exists("/p/app/target/debug/app"));
    }

    const DF: &[&str] = &["system", "df"];

    #[test]
    fn native_only_uses_tool_reclaimable() {
        let w = container_world();
        w.tools.respond(
            "podman",
            DF,
            0,
            "TYPE           TOTAL  ACTIVE  SIZE     RECLAIMABLE\nImages         3      1       1.5GB    1GB (66%)\nContainers     2      0       10kB     10kB (100%)\nLocal Volumes  1      1       5MB      0B (0%)\n",
        );
        let it = &w.engine.scan(&global()).unwrap()[0];
        assert_eq!(it.bytes.bytes_logical, 8192);
        assert_eq!(it.bytes.bytes_reclaimable, 1_000_010_000);
        assert!(it.bytes.estimate);
        assert_eq!(it.cost_key.as_deref(), Some(NATIVE_ONLY_KEY));
    }

    #[test]
    fn native_only_without_tool_reports_zero() {
        let w = container_world();
        let it = &w.engine.scan(&global()).unwrap()[0];
        assert_eq!(it.bytes.bytes_logical, 8192);
        assert_eq!(it.bytes.bytes_reclaimable, 0);
        assert!(it.bytes.estimate);
        assert_eq!(it.cost_key.as_deref(), Some(NATIVE_ONLY_KEY));
    }

    #[test]
    fn native_only_timeout_or_garbage_reports_zero() {
        let w = container_world();
        w.tools
            .fail("podman", DF, PortError::Io("timed out".to_owned()));
        assert_eq!(
            w.engine.scan(&global()).unwrap()[0].bytes.bytes_reclaimable,
            0
        );
        let w = container_world();
        w.tools
            .respond("podman", DF, 0, "TYPE\nImages what is this\n");
        assert_eq!(
            w.engine.scan(&global()).unwrap()[0].bytes.bytes_reclaimable,
            0
        );
        assert_eq!(w.tools.calls()[0].timeout_ms, 5_000);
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

    fn nested_world(with_sibling: bool) -> FakeWorld {
        use kitx9_sweep_rules::RuleSet;
        let rules = RuleSet::from_sources([(
            "t.toml",
            r#"
[[rule]]
id = "test.app-cache"
category = "other"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
[rule.paths]
linux = ["/c/*"]

[[rule]]
id = "test.chrome"
category = "browser"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
[rule.paths]
linux = ["/c/Google/Chrome/Cache"]
"#,
        )])
        .unwrap();
        let w = FakeWorld::with(FakeWorld::new().engine.vars().clone(), rules);
        if with_sibling {
            w.fs.add_file("/c/Google/other", 4096);
        }
        w.fs.add_file("/c/Google/Chrome/Cache/a", 8192);
        w.fs.add_file("/c/Google/Chrome/Cache/b", 4096);
        w
    }

    #[test]
    fn nested_items_count_each_byte_once() {
        let w = nested_world(true);
        let items = w.engine.scan(&global()).unwrap();
        assert_eq!(items.len(), 2);
        let google = items.iter().find(|i| i.path == "/c/Google").unwrap();
        let chrome = items
            .iter()
            .find(|i| i.rule.as_str() == "test.chrome")
            .unwrap();
        assert_eq!(chrome.bytes.bytes_logical, 12288);
        assert_eq!(
            google.bytes.bytes_logical, 4096,
            "only the file outside Chrome"
        );
        let total: Bytes = items.iter().map(|i| i.bytes).sum();
        assert_eq!(total.bytes_logical, 16384);
        // The ancestor keeps its own directory blocks plus the sibling file;
        // together the pair equals the whole tree measured once.
        assert_eq!(
            total.bytes_reclaimable,
            google.bytes.bytes_reclaimable + chrome.bytes.bytes_reclaimable
        );
        assert!(google.bytes.bytes_reclaimable < 5 * 4096);
    }

    #[test]
    fn ancestor_with_nothing_left_is_dropped() {
        let w = nested_world(false);
        let items = w.engine.scan(&global()).unwrap();
        assert!(items.iter().all(|i| i.path != "/c/Google"), "{items:?}");
        assert_eq!(items.len(), 1);
    }

    #[test]
    fn nesting_compares_components_not_strings() {
        assert!(is_inside(Os::Linux, "/a/b", "/a/b/c"));
        assert!(!is_inside(Os::Linux, "/a/b", "/a/bc"));
        assert!(!is_inside(Os::Linux, "/a/b", "/a/b"));
        assert!(!is_inside(Os::Linux, "/a/b", "/a/B/c"));
        assert!(is_inside(
            Os::Macos,
            "/Users/U/Library",
            "/users/u/library/Caches"
        ));
        assert!(is_inside(Os::Windows, r"C:\Users\U", "c:/users/u/AppData"));
        assert!(!is_inside(Os::Windows, r"C:\Users\U", r"C:\Users\Ux"));
    }

    fn bare(path: &str, logical: u64, reclaimable: u64) -> Item {
        use kitx9_sweep_core::{Category, Risk};
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Other,
            risk: Risk::Regenerable,
            rule: RuleId::new("test.x").unwrap(),
            bytes: Bytes {
                bytes_logical: logical,
                bytes_reclaimable: reclaimable,
                estimate: false,
            },
            reason_key: "r".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        }
    }

    #[test]
    fn dedup_keeps_siblings_and_never_matches_string_prefixes() {
        let items = vec![bare("/a/b", 100, 4096), bare("/a/bc", 50, 4096)];
        let out = dedup_nested(Os::Linux, items.clone(), |_| false);
        assert_eq!(out, items);
    }

    #[test]
    fn dedup_chain_subtracts_the_outermost_descendant_once() {
        let items = vec![
            bare("/a", 1000, 8192),
            bare("/a/b", 600, 4096),
            bare("/a/b/c", 200, 4096),
        ];
        let out = dedup_nested(Os::Linux, items, |_| false);
        // `/a/b` was measured with `/a/b/c` inside it, so the chain keeps
        // /a: 1000 - 600, /a/b: 600 - 200, /a/b/c: 200. Total 1000.
        assert_eq!(out.iter().map(|i| i.bytes.bytes_logical).sum::<u64>(), 1000);
        assert_eq!(out[0].bytes.bytes_logical, 400);
        assert_eq!(out[1].bytes.bytes_logical, 400);
        assert_eq!(out[2].bytes.bytes_logical, 200);
    }

    #[test]
    fn dedup_never_grows_an_item_and_totals_do_not_exceed_the_sum() {
        let items = vec![bare("/a", 100, 4096), bare("/a/b", 300, 8192)];
        let before: Bytes = items.iter().map(|i| i.bytes).sum();
        let out = dedup_nested(Os::Linux, items, |_| false);
        let after: Bytes = out.iter().map(|i| i.bytes).sum();
        assert!(after.bytes_logical <= before.bytes_logical);
        assert!(after.bytes_reclaimable <= before.bytes_reclaimable);
        // Saturates instead of underflowing; the emptied ancestor is dropped.
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].path, "/a/b");
    }
}
