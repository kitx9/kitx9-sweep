//! Rule conditions (`[rule.condition]`), checked against the file system.
//!
//! A condition is evaluated once per folder holding a rule's entries (the
//! parent of each entry) and the verdict is cached for the scan, the
//! re-derivation or the apply that asked. Every read goes through the
//! [`FileSystem`] port, never follows a link, and is bounded:
//!
//! * `recorded_path_missing` lists the folder once and reads the first
//!   [`HEAD_BYTES`] bytes of at most [`RECORD_FILES`] of its newest record
//!   files, parsing at most [`RECORD_LINES`] complete lines of each.
//! * `keep_link_target` reads each launcher link (`readlink`, not followed)
//!   and lists the folder once.
//!
//! Both fail closed: a folder that cannot be read, a record without the
//! field, or a link that cannot be resolved makes nothing in the folder a
//! candidate.

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Mutex;

use kitx9_sweep_core::{Os, RuleId};
use kitx9_sweep_rules::{Condition, PathVars, RuleDef, glob, vars};

use crate::ports::{EntryKind, FileSystem, PortError};
use crate::usecases::scan::is_absolute_for;

/// Most record files read per folder, newest first.
pub const RECORD_FILES: usize = 3;
/// Most bytes read from the start of each record file.
pub const HEAD_BYTES: usize = 64 * 1024;
/// Most complete lines parsed per record file.
pub const RECORD_LINES: usize = 16;

/// The verdict for one folder.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Folder {
    /// Nothing in the folder is a candidate.
    Refused,
    /// Every recorded path is gone; `newest_ms` is the newest record file.
    RecordsMissing { newest_ms: i64 },
    /// Everything except these entries (components) is a candidate.
    Keep(Vec<Vec<String>>),
}

/// What a passed condition tells the scanner about the entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Passed {
    /// Newest modification time (unix ms) the rule's `min_age_days` must
    /// also respect, beyond the entry's own.
    pub newest_ms: Option<i64>,
}

/// Evaluates rule conditions, caching one verdict per rule and folder.
pub(crate) struct Conditions<'a> {
    fs: &'a dyn FileSystem,
    os: Os,
    vars: &'a PathVars,
    cache: Mutex<HashMap<(RuleId, PathBuf), Folder>>,
}

impl<'a> Conditions<'a> {
    pub(crate) fn new(fs: &'a dyn FileSystem, os: Os, vars: &'a PathVars) -> Self {
        Self {
            fs,
            os,
            vars,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// Whether `path` passes `rule`'s condition. A rule without a condition
    /// always passes.
    pub(crate) fn check(&self, rule: &RuleDef, path: &Path) -> Option<Passed> {
        let Some(condition) = &rule.condition else {
            return Some(Passed::default());
        };
        let folder = path.parent()?;
        let key = (rule.id.clone(), folder.to_owned());
        let verdict = {
            let cached = self.cache.lock().unwrap().get(&key).cloned();
            match cached {
                Some(v) => v,
                None => {
                    let v = self.evaluate(condition, folder);
                    self.cache.lock().unwrap().insert(key, v.clone());
                    v
                }
            }
        };
        match verdict {
            Folder::Refused => None,
            Folder::RecordsMissing { newest_ms } => Some(Passed {
                newest_ms: Some(newest_ms),
            }),
            Folder::Keep(kept) => {
                let comps = components(path);
                let ci = self.os.case_insensitive();
                let is_kept = kept.iter().any(|k| same(k, &comps, ci));
                (!is_kept).then_some(Passed::default())
            }
        }
    }

    fn evaluate(&self, condition: &Condition, folder: &Path) -> Folder {
        match condition {
            Condition::RecordedPathMissing { field, files } => {
                self.records_missing(folder, field, files)
            }
            Condition::KeepLinkTarget { links, keep_newest } => {
                self.keep_link_targets(folder, links.for_os(self.os), *keep_newest)
            }
        }
    }

    fn records_missing(&self, folder: &Path, field: &str, files: &str) -> Folder {
        let ci = self.os.case_insensitive();
        let Ok(entries) = self.fs.read_dir(folder) else {
            return Folder::Refused;
        };
        let mut records: Vec<(i64, PathBuf)> = entries
            .into_iter()
            .filter(|e| e.meta.kind == EntryKind::File)
            .filter(|e| {
                e.path
                    .file_name()
                    .is_some_and(|n| glob::matches(files, &n.to_string_lossy(), ci))
            })
            .map(|e| (e.meta.identity.mtime.unix_ms(), e.path))
            .collect();
        let Some(newest_ms) = records.iter().map(|(m, _)| *m).max() else {
            return Folder::Refused;
        };
        records.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut recorded: Vec<String> = Vec::new();
        for (_, file) in records.iter().take(RECORD_FILES) {
            if let Some(value) = self.first_value(file, field)
                && !recorded.contains(&value)
            {
                recorded.push(value);
            }
        }
        if recorded.is_empty() {
            return Folder::Refused;
        }
        if recorded.iter().all(|p| self.path_is_gone(p)) {
            Folder::RecordsMissing { newest_ms }
        } else {
            Folder::Refused
        }
    }

    /// The first top-level string `field` among the first complete lines of
    /// `file`. A line cut by the read limit is not parsed.
    fn first_value(&self, file: &Path, field: &str) -> Option<String> {
        let head = self.fs.read_head(file, HEAD_BYTES).ok()?;
        let whole = head.len() < HEAD_BYTES;
        let mut lines: Vec<&[u8]> = head.split(|b| *b == b'\n').collect();
        // The last piece has no newline after it: complete only at the end
        // of the file.
        if !whole {
            lines.pop();
        }
        lines
            .into_iter()
            .take(RECORD_LINES)
            .filter(|l| !l.iter().all(u8::is_ascii_whitespace))
            .find_map(|line| {
                let value: serde_json::Value = serde_json::from_slice(line).ok()?;
                value.get(field)?.as_str().map(str::to_owned)
            })
    }

    /// Whether `recorded` is an absolute path that no longer exists, on a
    /// volume that is present: the root and the first two components below
    /// it still exist, so an unplugged disk does not look like a deleted
    /// folder. Anything unclear counts as present.
    fn path_is_gone(&self, recorded: &str) -> bool {
        if recorded.is_empty() || recorded.contains('\0') || !is_absolute_for(self.os, recorded) {
            return false;
        }
        let path = Path::new(recorded);
        if path.components().any(|c| c == Component::ParentDir) {
            return false;
        }
        match self.fs.symlink_metadata(path) {
            Err(PortError::NotFound(_)) => {}
            _ => return false,
        }
        let mut anchor = PathBuf::new();
        let mut normal = 0;
        for c in path.components() {
            anchor.push(c.as_os_str());
            if matches!(c, Component::Normal(_)) {
                normal += 1;
                if normal == 2 {
                    break;
                }
            }
        }
        // `/Users/me/x` needs `/Users/me`; a path too short to have an
        // anchor below it never counts as gone.
        normal == 2
            && anchor != path
            && self
                .fs
                .symlink_metadata(&anchor)
                .is_ok_and(|m| m.kind == EntryKind::Dir)
    }

    fn keep_link_targets(&self, folder: &Path, links: &[String], keep_newest: u32) -> Folder {
        let ci = self.os.case_insensitive();
        let folder_comps = components(folder);
        let mut kept: Vec<Vec<String>> = Vec::new();
        for template in links {
            let Ok(link) = vars::expand(template, self.vars) else {
                continue;
            };
            let meta = match self.fs.symlink_metadata(&link) {
                Ok(m) => m,
                Err(PortError::NotFound(_)) => continue,
                Err(_) => return Folder::Refused,
            };
            // A launcher that is not a link (a plain copy) does not say
            // which version is in use.
            if meta.kind != EntryKind::Link {
                return Folder::Refused;
            }
            let Ok(target) = self.fs.read_link(&link) else {
                return Folder::Refused;
            };
            let target = if is_absolute_for(self.os, &target.to_string_lossy()) {
                target
            } else {
                match link.parent() {
                    Some(dir) => dir.join(target),
                    None => return Folder::Refused,
                }
            };
            let target = components(&target);
            // The target must be an entry of the folder, or lie inside one.
            if target.len() <= folder_comps.len()
                || !same(&folder_comps, &target[..folder_comps.len()], ci)
            {
                return Folder::Refused;
            }
            kept.push(target[..=folder_comps.len()].to_vec());
        }
        if kept.is_empty() {
            return Folder::Refused;
        }
        let Ok(entries) = self.fs.read_dir(folder) else {
            return Folder::Refused;
        };
        let mut entries: Vec<_> = entries
            .into_iter()
            .filter(|e| e.meta.kind != EntryKind::Link)
            .collect();
        entries.sort_by(|a, b| {
            b.meta
                .identity
                .mtime
                .unix_ms()
                .cmp(&a.meta.identity.mtime.unix_ms())
                .then_with(|| b.path.cmp(&a.path))
        });
        for e in entries.iter().take(keep_newest as usize) {
            kept.push(components(&e.path));
        }
        Folder::Keep(kept)
    }
}

/// Lexical components of `path`: `.` dropped, `..` resolved, and a
/// Windows drive prefix (`C:`, `\\?\C:`) reduced to `C:`. Never touches
/// the disk. Paths come from this host, so its separators apply.
fn components(path: &Path) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in path.components() {
        match c {
            Component::Prefix(p) => out.push(match p.kind() {
                Prefix::Disk(d) | Prefix::VerbatimDisk(d) => format!("{}:", char::from(d)),
                _ => p.as_os_str().to_string_lossy().into_owned(),
            }),
            Component::RootDir | Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n.to_string_lossy().into_owned()),
        }
    }
    out
}

fn same(a: &[String], b: &[String], ci: bool) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            if ci {
                x.to_lowercase() == y.to_lowercase()
            } else {
                x == y
            }
        })
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use kitx9_sweep_core::run::SkipReason;
    use kitx9_sweep_core::{
        Approval, ApprovedBy, Item, Os, Plan, PlanAction, PlanItem, Risk, RunOutcome, Timestamp,
    };

    use crate::ports::{Clock, StateStore};
    use crate::testing::{FAKE_EPOCH, FakeWorld};
    use crate::usecases::scan::{MIN_AGE_KEY, ScanRequest};

    const DAY_MS: i64 = 86_400_000;
    const SESSIONS: &str = "ai-assistant.sessions-of-deleted-folders";
    const VERSIONS: &str = "ai-assistant.old-cli-versions";
    const PROJECTS: &str = "/home/u/.claude/projects";
    const S1: &str = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
    const S2: &str = "1a2b3c4d-5e6f-7081-92a3-b4c5d6e7f809";

    fn days_ago(days: i64) -> Timestamp {
        Timestamp::from_unix_ms(FAKE_EPOCH.unix_ms() - days * DAY_MS)
    }

    /// A transcript whose first line has no `cwd`, as the tool writes them.
    fn transcript(cwd: &str) -> String {
        format!(
            "{{\"type\":\"session-owner\"}}\n{{\"type\":\"user\",\"cwd\":{}}}\n{{\"type\":\"assistant\"}}\n",
            serde_json_string(cwd)
        )
    }

    fn serde_json_string(s: &str) -> String {
        serde_json::to_string(s).unwrap()
    }

    /// A project folder with one session (transcript, session folder and
    /// memory), all `age` days old.
    fn project(w: &FakeWorld, name: &str, records: &str, age: i64) -> String {
        let dir = format!("{PROJECTS}/{name}");
        let files = [
            format!("{dir}/{S1}.jsonl"),
            format!("{dir}/{S1}/subagents/agent-1.jsonl"),
            format!("{dir}/memory/MEMORY.md"),
            format!("{dir}/notes.md"),
        ];
        w.fs.add_file_with(&files[0], records);
        for f in &files[1..] {
            w.fs.add_file(f, 10);
        }
        for p in files.iter().map(String::as_str).chain([
            dir.as_str(),
            &format!("{dir}/{S1}"),
            &format!("{dir}/{S1}/subagents"),
            &format!("{dir}/memory"),
        ]) {
            w.fs.set_mtime(p, days_ago(age));
        }
        dir
    }

    fn rule_paths<'a>(items: &'a [Item], rule: &str) -> Vec<&'a str> {
        items
            .iter()
            .filter(|i| i.rule.as_str() == rule)
            .map(|i| i.path.as_str())
            .collect()
    }

    fn world() -> FakeWorld {
        let w = FakeWorld::new();
        // The parent of the deleted worktrees still exists.
        w.fs.add_dir("/home/u/wt");
        w.fs.add_file("/home/u/.claude/.credentials.json", 10);
        w.fs.add_file("/home/u/.claude/settings.json", 10);
        w.fs.add_file("/home/u/.claude/history.jsonl", 10);
        w
    }

    #[test]
    fn sessions_of_deleted_folders_are_candidates_and_everything_else_stays() {
        let w = world();
        let gone = project(&w, "-home-u-wt-gone", &transcript("/home/u/wt/gone"), 30);
        w.fs.add_dir("/home/u/wt/live");
        let live = project(&w, "-home-u-wt-live", &transcript("/home/u/wt/live"), 30);

        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let mut found = rule_paths(&items, SESSIONS);
        found.sort_unstable();
        assert_eq!(
            found,
            [format!("{gone}/{S1}"), format!("{gone}/{S1}.jsonl")],
            "only the transcript and its session folder"
        );
        for item in items.iter().filter(|i| i.rule.as_str() == SESSIONS) {
            assert_eq!(item.risk, Risk::UserData);
            assert!(!item.selected, "user data is never ticked");
            assert!(item.cost_key.as_deref() != Some(MIN_AGE_KEY));
        }
        // Memory, other files, the live folder and credentials never show up.
        assert!(items.iter().all(|i| {
            !i.path.contains("memory")
                && !i.path.ends_with("notes.md")
                && !i.path.starts_with(&live)
                && !i.path.contains("credentials")
                && !i.path.ends_with("settings.json")
                && !i.path.ends_with("history.jsonl")
        }));
    }

    #[test]
    fn folders_without_a_readable_cwd_or_on_a_missing_volume_are_skipped() {
        let w = world();
        project(
            &w,
            "-a",
            "{\"type\":\"user\"}\n{\"type\":\"assistant\"}\n",
            30,
        );
        project(&w, "-b", "not json\n", 30);
        project(&w, "-c", &transcript("relative/path"), 30);
        // An unplugged disk: the volume itself is missing.
        project(&w, "-d", &transcript("/media/disk/project"), 30);
        let denied = project(&w, "-e", &transcript("/home/u/wt/gone-e"), 30);
        w.fs.deny(&denied);
        // One transcript names a folder that still exists.
        let mixed = project(&w, "-f", &transcript("/home/u/wt/gone-f"), 30);
        w.fs.add_dir("/home/u/wt/live-f");
        w.fs.add_file_with(
            format!("{mixed}/{S2}.jsonl"),
            transcript("/home/u/wt/live-f"),
        );
        w.fs.set_mtime(format!("{mixed}/{S2}.jsonl"), days_ago(20));

        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        assert!(rule_paths(&items, SESSIONS).is_empty(), "{items:#?}");
    }

    #[test]
    fn a_folder_used_recently_is_kept_whole() {
        let w = world();
        let dir = project(&w, "-home-u-wt-gone", &transcript("/home/u/wt/gone"), 30);
        // A second, recent transcript in the same folder.
        w.fs.add_file_with(format!("{dir}/{S2}.jsonl"), transcript("/home/u/wt/gone"));
        w.fs.set_mtime(format!("{dir}/{S2}.jsonl"), days_ago(2));

        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let sessions: Vec<_> = items
            .iter()
            .filter(|i| i.rule.as_str() == SESSIONS)
            .collect();
        assert_eq!(sessions.len(), 3);
        for item in sessions {
            assert_eq!(item.cost_key.as_deref(), Some(MIN_AGE_KEY), "{}", item.path);
        }
    }

    fn approve_all(w: &FakeWorld, items: Vec<Item>) -> Plan {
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
        plan
    }

    #[test]
    fn sessions_are_skipped_at_apply_when_their_folder_reappears() {
        let w = world();
        let dir = project(&w, "-home-u-wt-gone", &transcript("/home/u/wt/gone"), 30);
        let items: Vec<Item> = w
            .engine
            .scan(&ScanRequest::default())
            .unwrap()
            .into_iter()
            .filter(|i| i.rule.as_str() == SESSIONS)
            .collect();
        assert_eq!(items.len(), 2);
        let refs: Vec<&Item> = items.iter().collect();
        assert!(w.engine.items_not_from_rules(&refs).unwrap().is_empty());

        // The worktree is created again after the scan.
        w.fs.add_dir("/home/u/wt/gone");
        assert_eq!(w.engine.items_not_from_rules(&refs).unwrap().len(), 2);
        let plan = approve_all(&w, items);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.skipped.len(), 2);
        for entry in &report.skipped {
            assert!(matches!(
                entry.outcome,
                RunOutcome::Skipped {
                    reason: SkipReason::Changed
                }
            ));
        }
        assert!(w.fs.exists(format!("{dir}/{S1}.jsonl")));
    }

    #[test]
    fn sessions_of_a_deleted_folder_are_trashed_and_memory_stays() {
        let w = world();
        let dir = project(&w, "-home-u-wt-gone", &transcript("/home/u/wt/gone"), 30);
        let items: Vec<Item> = w
            .engine
            .scan(&ScanRequest::default())
            .unwrap()
            .into_iter()
            .filter(|i| i.rule.as_str() == SESSIONS)
            .collect();
        let plan = approve_all(&w, items);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
        assert!(!w.fs.exists(format!("{dir}/{S1}.jsonl")));
        assert!(!w.fs.exists(format!("{dir}/{S1}")));
        assert!(w.fs.exists(format!("{dir}/memory/MEMORY.md")));
        assert!(w.fs.exists(format!("{dir}/notes.md")));
        assert!(w.fs.exists("/home/u/.claude/.credentials.json"));
    }

    const VERSIONS_DIR: &str = "/home/u/.local/share/claude/versions";
    const LAUNCHER: &str = "/home/u/.local/bin/claude";

    fn versions(w: &FakeWorld) {
        for (v, age) in [("2.1.1", 40), ("2.1.2", 30), ("2.1.3", 20), ("2.1.4", 10)] {
            let p = format!("{VERSIONS_DIR}/{v}");
            w.fs.add_file(&p, 1000);
            w.fs.set_mtime(&p, days_ago(age));
        }
    }

    #[test]
    fn old_versions_keep_the_launcher_target_and_the_newest() {
        let w = FakeWorld::new();
        versions(&w);
        w.fs.add_link_to(LAUNCHER, format!("{VERSIONS_DIR}/2.1.2"));
        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let mut found = rule_paths(&items, VERSIONS);
        found.sort_unstable();
        assert_eq!(
            found,
            [
                format!("{VERSIONS_DIR}/2.1.1"),
                format!("{VERSIONS_DIR}/2.1.3")
            ]
        );
        for item in items.iter().filter(|i| i.rule.as_str() == VERSIONS) {
            assert_eq!(item.risk, Risk::Redownload);
            assert!(item.selected, "re-downloadable versions are ticked");
        }

        // A relative launcher target works too.
        let w = FakeWorld::new();
        versions(&w);
        w.fs.add_link_to(LAUNCHER, "../share/claude/versions/2.1.1");
        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        let mut found = rule_paths(&items, VERSIONS);
        found.sort_unstable();
        assert_eq!(
            found,
            [
                format!("{VERSIONS_DIR}/2.1.2"),
                format!("{VERSIONS_DIR}/2.1.3")
            ]
        );
    }

    #[test]
    fn no_version_is_a_candidate_without_a_resolvable_launcher() {
        let cases: [&dyn Fn(&FakeWorld); 4] = [
            // No launcher at all.
            &|_| {},
            // A plain copy, not a link.
            &|w| {
                w.fs.add_file(LAUNCHER, 1000);
            },
            // A link that points outside the versions folder.
            &|w| w.fs.add_link_to(LAUNCHER, "/opt/tool/bin/claude"),
            // A link whose target cannot be read.
            &|w| w.fs.add_link(LAUNCHER),
        ];
        for arrange in cases {
            let w = FakeWorld::new();
            versions(&w);
            arrange(&w);
            let items = w.engine.scan(&ScanRequest::default()).unwrap();
            assert!(rule_paths(&items, VERSIONS).is_empty(), "{items:#?}");
        }
    }

    #[test]
    fn a_version_the_launcher_switched_to_is_skipped_at_apply() {
        let w = FakeWorld::new();
        versions(&w);
        w.fs.add_link_to(LAUNCHER, format!("{VERSIONS_DIR}/2.1.4"));
        let items: Vec<Item> = w
            .engine
            .scan(&ScanRequest::default())
            .unwrap()
            .into_iter()
            .filter(|i| i.rule.as_str() == VERSIONS)
            .collect();
        assert_eq!(items.len(), 3);
        // The launcher now points at an older version.
        w.fs.remove_tree(Path::new(LAUNCHER));
        w.fs.add_link_to(LAUNCHER, format!("{VERSIONS_DIR}/2.1.1"));
        let plan = approve_all(&w, items);
        let report = w.engine.apply_plan(&plan).unwrap();
        assert_eq!(report.skipped.len(), 1);
        assert_eq!(report.skipped[0].path, format!("{VERSIONS_DIR}/2.1.1"));
        assert!(w.fs.exists(format!("{VERSIONS_DIR}/2.1.1")));
        assert!(!w.fs.exists(format!("{VERSIONS_DIR}/2.1.2")));
        assert!(w.fs.exists(format!("{VERSIONS_DIR}/2.1.4")));
    }

    #[test]
    fn record_reads_are_bounded() {
        let w = world();
        // The field sits past the read limit: not found, so not a candidate.
        let mut records = String::new();
        while records.len() < super::HEAD_BYTES {
            records.push_str("{\"type\":\"queue-operation\",\"pad\":\"xxxxxxxxxxxxxxxx\"}\n");
        }
        records.push_str(&transcript("/home/u/wt/gone"));
        project(&w, "-home-u-wt-gone", &records, 30);
        let items = w.engine.scan(&ScanRequest::default()).unwrap();
        assert!(rule_paths(&items, SESSIONS).is_empty());
    }
}
