use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use kitx9_sweep_core::{Approval, Plan, PlanHash, Policy, Run, RunId, ScanRecord, UserSettings};
use kitx9_sweep_engine::ports::{PlanLock, PortError, PortResult, StateStore};
use serde::Serialize;
use serde::de::DeserializeOwned;

const PLANS: &str = "plans";
const APPROVALS: &str = "approvals";
const RUNS: &str = "runs";
const LOCKS: &str = "locks";
const SCAN_FILE: &str = "scan.json";
const POLICY_FILE: &str = "policy.json";
const SETTINGS_FILE: &str = "settings.json";

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// JSON files in the per-user state directory: `plans/<hash>.json`,
/// `approvals/<hash>.json`, `runs/<run-id>.json`, `scan.json` (the latest
/// scan), `policy.json` (the auto-approve policy) and `settings.json` (the
/// user's project roots and exclusions), plus `locks/<hash>.lock`
/// (per-plan apply locks, see [`StateStore::lock_plan`]).
///
/// Every write goes to a temporary file in the same directory (created
/// exclusively, so no existing path or link is followed), is synced, and is
/// renamed over the target, so a reader never sees a partial file. On Unix,
/// directories are created `0700` and files `0600`. A directory of the store
/// that is a symlink or other link is refused, never followed.
#[derive(Debug)]
pub struct FsStateStore {
    dir: PathBuf,
}

impl FsStateStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn sub(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    fn file(&self, sub: &str, id: &str) -> PortResult<PathBuf> {
        check_id(id)?;
        Ok(self.sub(sub).join(format!("{id}.json")))
    }

    fn write<T: Serialize>(&self, dir: &Path, path: &Path, value: &T) -> PortResult<()> {
        let mut bytes =
            serde_json::to_vec_pretty(value).map_err(|e| PortError::Io(e.to_string()))?;
        bytes.push(b'\n');
        ensure_dir(&self.dir)?;
        if dir != self.dir {
            ensure_dir(dir)?;
        }
        let tmp = dir.join(format!(
            ".tmp-{}-{}",
            std::process::id(),
            TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| {
            let mut f = create_private(&tmp)?;
            f.write_all(&bytes)?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, path)
        })();
        if let Err(e) = result {
            let _ = fs::remove_file(&tmp);
            return Err(io_err(path, e));
        }
        Ok(())
    }

    fn read<T: DeserializeOwned>(path: &Path) -> PortResult<Option<T>> {
        match fs::symlink_metadata(path) {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(PortError::IsLink(path.display().to_string()));
            }
            Ok(m) if !m.is_file() => {
                return Err(PortError::Io(format!("not a file: {}", path.display())));
            }
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(io_err(path, e)),
        }
        let bytes = fs::read(path).map_err(|e| io_err(path, e))?;
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| PortError::Io(format!("{}: {e}", path.display())))
    }

    fn list(&self, sub: &str) -> PortResult<Vec<String>> {
        let dir = self.sub(sub);
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(io_err(&dir, e)),
        };
        if fs::symlink_metadata(&dir).is_ok_and(|m| !m.is_dir()) {
            return Err(PortError::IsLink(dir.display().to_string()));
        }
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| io_err(&dir, e))?;
            if !entry.file_type().is_ok_and(|t| t.is_file()) {
                continue;
            }
            let name = entry.file_name();
            if let Some(id) = name.to_str().and_then(|n| n.strip_suffix(".json"))
                && check_id(id).is_ok()
            {
                ids.push(id.to_owned());
            }
        }
        ids.sort();
        Ok(ids)
    }
}

/// Ids become file names: letters, digits, `-`, `_` and `.` only, and never
/// a name starting with a dot, so no id can leave its directory.
fn check_id(id: &str) -> PortResult<()> {
    let ok = !id.is_empty()
        && id.len() <= 128
        && !id.starts_with('.')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(PortError::NotFound(id.to_owned()))
    }
}

fn io_err(path: &Path, e: std::io::Error) -> PortError {
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(path.display().to_string()),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(path.display().to_string()),
        _ => PortError::Io(format!("{}: {e}", path.display())),
    }
}

/// Creates `dir` (and parents) if missing, `0700` on Unix. An existing
/// directory that is a link is refused (see the OS `create_private_dir`).
fn ensure_dir(dir: &Path) -> PortResult<()> {
    crate::native::fs::create_private_dir(dir)
}

fn create_private(path: &Path) -> std::io::Result<File> {
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
    opts.open(path)
}

impl StateStore for FsStateStore {
    fn state_dir(&self) -> PathBuf {
        self.dir.clone()
    }

    fn save_plan(&self, plan: &Plan) -> PortResult<()> {
        let path = self.file(PLANS, plan.plan_hash.as_str())?;
        self.write(&self.sub(PLANS), &path, plan)
    }

    fn load_plan(&self, hash: &PlanHash) -> PortResult<Plan> {
        let path = self.file(PLANS, hash.as_str())?;
        Self::read(&path)?.ok_or_else(|| PortError::NotFound(hash.to_string()))
    }

    fn plan_path(&self, hash: &PlanHash) -> Option<PathBuf> {
        self.file(PLANS, hash.as_str()).ok()
    }

    fn list_plans(&self) -> PortResult<Vec<PlanHash>> {
        Ok(self.list(PLANS)?.into_iter().map(PlanHash).collect())
    }

    fn save_approval(&self, approval: &Approval) -> PortResult<()> {
        let path = self.file(APPROVALS, approval.plan_hash.as_str())?;
        self.write(&self.sub(APPROVALS), &path, approval)
    }

    fn load_approval(&self, hash: &PlanHash) -> PortResult<Option<Approval>> {
        Self::read(&self.file(APPROVALS, hash.as_str())?)
    }

    /// Written exactly like an approval: temporary file, sync, rename;
    /// `0600` in a `0700` directory on Unix; a link in place of the file or
    /// the directory is refused.
    fn save_policy(&self, policy: &Policy) -> PortResult<()> {
        self.write(&self.dir, &self.dir.join(POLICY_FILE), policy)
    }

    /// A link in place of `policy.json` is refused, not read; a file that
    /// does not parse as `policy@1` (unknown fields included) is an error.
    fn load_policy(&self) -> PortResult<Option<Policy>> {
        Self::read(&self.dir.join(POLICY_FILE))
    }

    /// Written like the policy: temporary file, sync, rename; private; a
    /// link in place of the file or the directory is refused.
    fn save_settings(&self, settings: &UserSettings) -> PortResult<()> {
        self.write(&self.dir, &self.dir.join(SETTINGS_FILE), settings)
    }

    /// A link in place of `settings.json` is refused, not read; a file that
    /// does not parse as `settings@1` (unknown fields included) is an error.
    fn load_settings(&self) -> PortResult<Option<UserSettings>> {
        Self::read(&self.dir.join(SETTINGS_FILE))
    }

    fn save_scan(&self, scan: &ScanRecord) -> PortResult<()> {
        self.write(&self.dir, &self.dir.join(SCAN_FILE), scan)
    }

    fn load_latest_scan(&self) -> PortResult<Option<ScanRecord>> {
        Self::read(&self.dir.join(SCAN_FILE))
    }

    fn save_run(&self, run: &Run) -> PortResult<()> {
        let path = self.file(RUNS, &run.id.0)?;
        self.write(&self.sub(RUNS), &path, run)
    }

    fn load_run(&self, id: &RunId) -> PortResult<Run> {
        let path = self.file(RUNS, &id.0)?;
        Self::read(&path)?.ok_or_else(|| PortError::NotFound(id.to_string()))
    }

    fn list_runs(&self) -> PortResult<Vec<RunId>> {
        Ok(self.list(RUNS)?.into_iter().map(RunId).collect())
    }

    fn run_path(&self, id: &RunId) -> Option<PathBuf> {
        self.file(RUNS, &id.0).ok()
    }

    /// An OS file lock on `locks/<hash>.lock`, taken without waiting. The
    /// kernel releases it when the handle closes or the process dies, so a
    /// lock file left behind by a killed process does not block anything.
    /// A link in place of the file or the directory is refused.
    fn lock_plan(&self, hash: &PlanHash) -> PortResult<PlanLock> {
        check_id(hash.as_str())?;
        ensure_dir(&self.dir)?;
        let dir = self.sub(LOCKS);
        ensure_dir(&dir)?;
        let path = dir.join(format!("{}.lock", hash.as_str()));
        crate::native::fs::lock_exclusive(&path).map(PlanLock::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_core::{
        ApprovedBy, Bytes, Category, Item, ItemId, Os, PlanAction, PlanItem, Risk, RuleId,
        Timestamp,
    };

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-state-test-{tag}-{}-{}",
                std::process::id(),
                TMP_COUNTER.fetch_add(1, Ordering::Relaxed)
            ));
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn item(path: &str) -> Item {
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 8,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        }
    }

    fn plan(path: &str) -> Plan {
        Plan::new(
            Os::Linux,
            Timestamp::from_unix_ms(1_796_515_200_000),
            vec![PlanItem {
                item: item(path),
                action: PlanAction::Trash,
            }],
        )
    }

    #[test]
    fn round_trips_every_kind() {
        let t = TempDir::new("rt");
        let store = FsStateStore::new(t.0.join("state"));
        assert_eq!(store.list_plans().unwrap(), vec![]);
        assert_eq!(store.load_latest_scan().unwrap(), None);

        let p1 = plan("/a");
        let p2 = plan("/b");
        store.save_plan(&p1).unwrap();
        store.save_plan(&p2).unwrap();
        store.save_plan(&p1).unwrap();
        assert_eq!(store.load_plan(&p1.plan_hash).unwrap(), p1);
        let mut expected = vec![p1.plan_hash.clone(), p2.plan_hash.clone()];
        expected.sort();
        assert_eq!(store.list_plans().unwrap(), expected);

        let missing = PlanHash("0".repeat(64));
        assert!(matches!(
            store.load_plan(&missing),
            Err(PortError::NotFound(_))
        ));
        assert_eq!(store.load_approval(&missing).unwrap(), None);
        let a = Approval::new(
            p1.plan_hash.clone(),
            ApprovedBy::Tty,
            Timestamp(1),
            Timestamp(2),
        );
        store.save_approval(&a).unwrap();
        assert_eq!(store.load_approval(&p1.plan_hash).unwrap(), Some(a));

        let run = Run::new(RunId("run-1".into()), p1.plan_hash.clone(), Timestamp(5));
        store.save_run(&run).unwrap();
        assert_eq!(store.load_run(&run.id).unwrap(), run);
        assert_eq!(store.list_runs().unwrap(), vec![run.id.clone()]);
        assert!(matches!(
            store.load_run(&RunId("nope".into())),
            Err(PortError::NotFound(_))
        ));

        let first = ScanRecord::new(Timestamp(1), vec![item("/a")]);
        let second = ScanRecord::new(Timestamp(2), vec![item("/b")]);
        store.save_scan(&first).unwrap();
        store.save_scan(&second).unwrap();
        assert_eq!(store.load_latest_scan().unwrap(), Some(second));
    }

    #[test]
    fn writes_leave_no_temp_files() {
        let t = TempDir::new("tmp");
        let store = FsStateStore::new(t.0.clone());
        store.save_plan(&plan("/a")).unwrap();
        store
            .save_scan(&ScanRecord::new(Timestamp(1), vec![]))
            .unwrap();
        for d in [t.0.clone(), t.0.join(PLANS)] {
            for e in fs::read_dir(d).unwrap() {
                let name = e.unwrap().file_name();
                assert!(!name.to_string_lossy().starts_with(".tmp"), "{name:?}");
            }
        }
    }

    #[test]
    fn ids_cannot_leave_their_directory() {
        let t = TempDir::new("ids");
        let store = FsStateStore::new(t.0.clone());
        for bad in ["../x", "a/b", "a\\b", "", ".hidden", "x y"] {
            let id = RunId(bad.into());
            assert!(store.load_run(&id).is_err(), "{bad:?}");
            let run = Run::new(id, PlanHash("a".repeat(64)), Timestamp(0));
            assert!(store.save_run(&run).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn corrupt_files_are_errors_not_panics() {
        let t = TempDir::new("bad");
        let store = FsStateStore::new(t.0.clone());
        let p = plan("/a");
        store.save_plan(&p).unwrap();
        fs::write(
            t.0.join(PLANS).join(format!("{}.json", p.plan_hash)),
            b"{ nope",
        )
        .unwrap();
        assert!(matches!(
            store.load_plan(&p.plan_hash),
            Err(PortError::Io(_))
        ));
    }

    #[test]
    fn plan_lock_is_exclusive_and_released_on_drop() {
        let t = TempDir::new("lock");
        let store = FsStateStore::new(t.0.join("state"));
        let a = PlanHash("a".repeat(64));
        let b = PlanHash("b".repeat(64));

        // Other tests in this process spawn children; between fork and exec
        // a child briefly shares every open lock, so a relock may need to
        // wait for that child to exec (close-on-exec then drops its copy).
        let relock = |h: &PlanHash| {
            for _ in 0..200 {
                match store.lock_plan(h) {
                    Err(PortError::Locked(_)) => {
                        std::thread::sleep(std::time::Duration::from_millis(5))
                    }
                    other => return other,
                }
            }
            store.lock_plan(h)
        };

        let held = store.lock_plan(&a).unwrap();
        assert!(matches!(store.lock_plan(&a), Err(PortError::Locked(_))));
        // Another plan is not affected.
        let _other = store.lock_plan(&b).unwrap();
        drop(held);
        let again = relock(&a).unwrap();
        drop(again);

        // The lock file stays behind, and that alone does not block: a stale
        // file (nobody holds the OS lock) is taken at once.
        let file = t.0.join(format!("state/locks/{a}.lock"));
        assert!(file.is_file());
        let _relocked = relock(&a).unwrap();
        assert!(store.lock_plan(&PlanHash("../x".into())).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn plan_lock_file_is_private_and_links_are_refused() {
        use std::os::unix::fs::{MetadataExt, symlink};

        let t = TempDir::new("lockperm");
        let store = FsStateStore::new(t.0.join("state"));
        let a = PlanHash("a".repeat(64));
        drop(store.lock_plan(&a).unwrap());
        let file = t.0.join(format!("state/locks/{a}.lock"));
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(t.0.join("state/locks")).unwrap().mode() & 0o777,
            0o700
        );

        // A link planted in place of the lock file is not followed.
        let outside = t.0.join("outside");
        fs::write(&outside, b"x").unwrap();
        fs::remove_file(&file).unwrap();
        symlink(&outside, &file).unwrap();
        assert!(matches!(store.lock_plan(&a), Err(PortError::IsLink(_))));
        assert_eq!(fs::read(&outside).unwrap(), b"x");

        // A link planted in place of the lock directory is not followed.
        fs::remove_file(&file).unwrap();
        fs::remove_dir(t.0.join("state/locks")).unwrap();
        let target = t.0.join("elsewhere");
        fs::create_dir(&target).unwrap();
        symlink(&target, t.0.join("state/locks")).unwrap();
        assert!(matches!(store.lock_plan(&a), Err(PortError::IsLink(_))));
        assert!(fs::read_dir(&target).unwrap().next().is_none());
    }

    #[test]
    fn policy_round_trips_and_bad_files_are_errors() {
        use kitx9_sweep_core::{HumanSurface, PolicySettings};

        let t = TempDir::new("policy");
        let store = FsStateStore::new(t.0.join("state"));
        assert_eq!(store.load_policy().unwrap(), None);
        let p = Policy::new(
            &PolicySettings {
                enabled: true,
                max_bytes: Some(5),
                ..PolicySettings::default()
            },
            Timestamp(1),
            HumanSurface::Tty,
        );
        store.save_policy(&p).unwrap();
        assert_eq!(store.load_policy().unwrap(), Some(p.clone()));
        let file = t.0.join("state/policy.json");
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        v["allow_everything"] = true.into();
        fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(store.load_policy().is_err(), "unknown fields are refused");
        fs::write(&file, b"{").unwrap();
        assert!(store.load_policy().is_err());
    }

    #[test]
    fn settings_round_trip_missing_file_is_none_and_bad_files_are_errors() {
        let t = TempDir::new("settings");
        let store = FsStateStore::new(t.0.join("state"));
        assert_eq!(store.load_settings().unwrap(), None);
        let s = UserSettings {
            project_roots: vec!["/home/u/code".into()],
            exclusions: vec!["/home/u/keep".into()],
            ..UserSettings::default()
        };
        store.save_settings(&s).unwrap();
        assert!(t.0.join("state/settings.json").is_file());
        assert_eq!(store.load_settings().unwrap(), Some(s));
        let file = t.0.join("state/settings.json");
        let mut v: serde_json::Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        v["allow"] = serde_json::json!(["/home/u/.ssh"]);
        fs::write(&file, serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(store.load_settings().is_err(), "unknown fields are refused");
        fs::write(&file, b"{").unwrap();
        assert!(store.load_settings().is_err());
    }

    #[cfg(unix)]
    #[test]
    fn settings_file_is_private_and_links_are_refused() {
        use std::os::unix::fs::{MetadataExt, symlink};

        let t = TempDir::new("settings-perm");
        let store = FsStateStore::new(t.0.join("state"));
        let s = UserSettings::default();
        store.save_settings(&s).unwrap();
        let file = t.0.join("state/settings.json");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        let outside = t.0.join("outside.json");
        fs::write(&outside, serde_json::to_vec(&s).unwrap()).unwrap();
        fs::remove_file(&file).unwrap();
        symlink(&outside, &file).unwrap();
        assert!(matches!(store.load_settings(), Err(PortError::IsLink(_))));
    }

    #[cfg(unix)]
    #[test]
    fn policy_file_is_private_and_links_are_refused() {
        use kitx9_sweep_core::{HumanSurface, PolicySettings};
        use std::os::unix::fs::{MetadataExt, symlink};

        let t = TempDir::new("policy-perm");
        let store = FsStateStore::new(t.0.join("state"));
        let on = PolicySettings {
            enabled: true,
            ..PolicySettings::default()
        };
        let p = Policy::new(&on, Timestamp(1), HumanSurface::Tty);
        store.save_policy(&p).unwrap();
        let file = t.0.join("state/policy.json");
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o777, 0o600);
        assert_eq!(
            fs::metadata(t.0.join("state")).unwrap().mode() & 0o777,
            0o700
        );

        // A link planted in place of policy.json is neither read nor
        // written through.
        let outside = t.0.join("outside.json");
        fs::write(&outside, serde_json::to_vec(&p).unwrap()).unwrap();
        fs::remove_file(&file).unwrap();
        symlink(&outside, &file).unwrap();
        assert!(matches!(store.load_policy(), Err(PortError::IsLink(_))));
        let before = fs::read(&outside).unwrap();
        // Saving replaces the link itself (rename over it); the target is
        // never written.
        store.save_policy(&p).unwrap();
        assert_eq!(fs::read(&outside).unwrap(), before);
        assert!(
            !fs::symlink_metadata(&file)
                .unwrap()
                .file_type()
                .is_symlink()
        );

        // A link in place of the state directory is refused.
        let target = t.0.join("elsewhere");
        fs::create_dir(&target).unwrap();
        symlink(&target, t.0.join("linked-state")).unwrap();
        let store = FsStateStore::new(t.0.join("linked-state"));
        assert!(store.save_policy(&p).is_err());
        assert!(fs::read_dir(&target).unwrap().next().is_none());
    }

    #[cfg(unix)]
    #[test]
    fn permissions_are_private_and_links_are_refused() {
        use std::os::unix::fs::{MetadataExt, symlink};

        let t = TempDir::new("perm");
        let store = FsStateStore::new(t.0.join("state"));
        let p = plan("/a");
        store.save_plan(&p).unwrap();
        store
            .save_scan(&ScanRecord::new(Timestamp(1), vec![]))
            .unwrap();
        let mode = |p: &Path| fs::metadata(p).unwrap().mode() & 0o777;
        assert_eq!(mode(&t.0.join("state")), 0o700);
        assert_eq!(mode(&t.0.join("state/plans")), 0o700);
        assert_eq!(mode(&t.0.join("state/scan.json")), 0o600);
        assert_eq!(
            mode(&t.0.join(format!("state/plans/{}.json", p.plan_hash))),
            0o600
        );

        // A link planted in place of a store directory is not followed.
        let target = t.0.join("elsewhere");
        fs::create_dir(&target).unwrap();
        symlink(&target, t.0.join("state/runs")).unwrap();
        let run = Run::new(RunId("r".into()), p.plan_hash.clone(), Timestamp(0));
        assert!(matches!(store.save_run(&run), Err(PortError::IsLink(_))));
        assert!(fs::read_dir(&target).unwrap().next().is_none());
        assert!(store.list_runs().is_err());

        // A link planted in place of a file is not read.
        let outside = t.0.join("outside.json");
        fs::write(&outside, b"{}").unwrap();
        symlink(&outside, t.0.join("state/scan.json.link")).unwrap();
        fs::remove_file(t.0.join("state/scan.json")).unwrap();
        symlink(&outside, t.0.join("state/scan.json")).unwrap();
        assert!(matches!(
            store.load_latest_scan(),
            Err(PortError::IsLink(_))
        ));
    }
}
