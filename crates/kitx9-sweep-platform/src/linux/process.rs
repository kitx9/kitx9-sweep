use std::collections::HashSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use kitx9_sweep_core::HeldBy;
use kitx9_sweep_engine::ports::{PortError, PortResult, ProcessInfo, ProcessProbe};

/// How long a `/proc` open-file snapshot is reused across `holders` calls
/// during a single scan.
const SNAPSHOT_TTL: Duration = Duration::from_secs(2);

const PROC_ROOT: &str = "/proc";
const DELETED_SUFFIX: &[u8] = b" (deleted)";

struct ProcessEntry {
    pid: u32,
    name: String,
    paths: Vec<PathBuf>,
}

struct CachedSnapshot {
    captured_at: Instant,
    entries: Vec<ProcessEntry>,
}

static SNAPSHOT_CACHE: Mutex<Option<CachedSnapshot>> = Mutex::new(None);

/// Held-file detection by scanning `/proc/*/fd` and `/proc/*/cwd`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeProcessProbe;

impl NativeProcessProbe {
    /// Returns `true` if `pid` refers to a currently live process.
    #[allow(dead_code)]
    pub fn is_pid_alive(&self, pid: u32) -> bool {
        is_pid_alive_raw(pid)
    }

    /// Drops the cached process snapshot so the next `holders` call captures a
    /// fresh one immediately.
    #[allow(dead_code)]
    pub fn invalidate_cache(&self) {
        let mut guard = SNAPSHOT_CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = None;
    }
}

impl ProcessProbe for NativeProcessProbe {
    fn holders(&self, path: &Path) -> PortResult<Vec<HeldBy>> {
        let mut guard = SNAPSHOT_CACHE
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        let needs_refresh = match guard.as_ref() {
            Some(snapshot) => snapshot.captured_at.elapsed() >= SNAPSHOT_TTL,
            None => true,
        };
        if needs_refresh {
            let entries = capture_snapshot()?;
            *guard = Some(CachedSnapshot {
                captured_at: Instant::now(),
                entries,
            });
        }

        let snapshot = guard.as_ref().expect("snapshot populated above");
        let mut out = Vec::new();
        for entry in &snapshot.entries {
            if entry.paths.iter().any(|held| held.starts_with(path)) && is_pid_alive_raw(entry.pid)
            {
                out.push(HeldBy {
                    pid: entry.pid,
                    name: entry.name.clone(),
                });
            }
        }
        out.sort_by_key(|h| h.pid);
        Ok(out)
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        let uid = current_uid();
        let entries = fs::read_dir(PROC_ROOT)
            .map_err(|e| PortError::Io(format!("read_dir {PROC_ROOT}: {e}")))?;

        let mut out = Vec::new();
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let Some(pid) = parse_pid(&entry.file_name()) else {
                continue;
            };
            let proc_dir = entry.path();
            if !owned_by(&proc_dir, uid) {
                continue;
            }
            if let Some(name) = read_comm(&proc_dir) {
                out.push(ProcessInfo { pid, name });
            }
        }
        out.sort_by_key(|p| p.pid);
        Ok(out)
    }
}

fn is_pid_alive_raw(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Ok(raw_pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: `kill(pid, 0)` performs an existence/permission check without
    // sending any signal. `raw_pid` is strictly positive (`pid > 0`), so it
    // never targets a process group or all processes.
    let rc = unsafe { libc::kill(raw_pid, 0) };
    if rc == 0 {
        return true;
    }
    matches!(io::Error::last_os_error().raw_os_error(), Some(libc::EPERM))
}

fn current_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions and always succeeds.
    unsafe { libc::geteuid() }
}

fn parse_pid(name: &std::ffi::OsStr) -> Option<u32> {
    let s = name.to_str()?;
    let pid: u32 = s.parse().ok()?;
    (pid > 0).then_some(pid)
}

fn owned_by(proc_dir: &Path, uid: u32) -> bool {
    fs::symlink_metadata(proc_dir)
        .map(|meta| meta.uid() == uid)
        .unwrap_or(false)
}

fn read_comm(proc_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(proc_dir.join("comm")).ok()?;
    Some(raw.trim_end_matches(['\n', '\r']).to_owned())
}

/// Strips Linux's ` (deleted)` suffix from `/proc/<pid>/fd/*` and `cwd`
/// link targets and drops pseudo-targets (`pipe:[…]`, `socket:[…]`, etc.).
fn normalize_proc_target(target: PathBuf) -> Option<PathBuf> {
    let bytes = target.as_os_str().as_bytes();
    if !bytes.starts_with(b"/") {
        return None;
    }
    if let Some(stripped) = bytes.strip_suffix(DELETED_SUFFIX) {
        return Some(PathBuf::from(OsString::from_vec(stripped.to_vec())));
    }
    Some(target)
}

fn collect_proc_paths(proc_dir: &Path) -> Vec<PathBuf> {
    let mut unique = HashSet::new();

    // Reading `/proc/<pid>/cwd` yields the kernel-reported path string
    // without traversing or opening the target directory.
    if let Ok(cwd) = fs::read_link(proc_dir.join("cwd")) {
        if let Some(path) = normalize_proc_target(cwd) {
            unique.insert(path);
        }
    }

    if let Ok(fds) = fs::read_dir(proc_dir.join("fd")) {
        for fd_entry in fds {
            let Ok(fd_entry) = fd_entry else {
                continue;
            };
            if let Ok(target) = fs::read_link(fd_entry.path()) {
                if let Some(path) = normalize_proc_target(target) {
                    unique.insert(path);
                }
            }
        }
    }

    unique.into_iter().collect()
}

fn capture_snapshot() -> PortResult<Vec<ProcessEntry>> {
    let uid = current_uid();
    let entries =
        fs::read_dir(PROC_ROOT).map_err(|e| PortError::Io(format!("read_dir {PROC_ROOT}: {e}")))?;

    let mut out = Vec::new();
    for entry in entries {
        let Ok(entry) = entry else {
            continue;
        };
        let Some(pid) = parse_pid(&entry.file_name()) else {
            continue;
        };
        let proc_dir = entry.path();
        if !owned_by(&proc_dir, uid) {
            continue;
        }
        let Some(name) = read_comm(&proc_dir) else {
            continue;
        };
        let paths = collect_proc_paths(&proc_dir);
        if !paths.is_empty() {
            out.push(ProcessEntry { pid, name, paths });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn make_temp_dir(label: &str) -> PathBuf {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "kitx9-sweep-procprobe-{label}-{}-{n}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn normalize_proc_target_handles_regular_deleted_and_pseudo_targets() {
        assert_eq!(
            normalize_proc_target(PathBuf::from("/tmp/work/file.txt")),
            Some(PathBuf::from("/tmp/work/file.txt"))
        );
        assert_eq!(
            normalize_proc_target(PathBuf::from("/tmp/work/file.txt (deleted)")),
            Some(PathBuf::from("/tmp/work/file.txt"))
        );
        assert_eq!(normalize_proc_target(PathBuf::from("pipe:[12345]")), None);
        assert_eq!(normalize_proc_target(PathBuf::from("socket:[67890]")), None);
        assert_eq!(
            normalize_proc_target(PathBuf::from("anon_inode:[eventpoll]")),
            None
        );
    }

    #[test]
    fn detects_child_holding_open_file_and_clears_after_exit() {
        let dir = make_temp_dir("open-file");
        let sibling = PathBuf::from(format!("{}-sibling", dir.display()));
        fs::create_dir_all(&sibling).expect("create sibling dir");
        let held_file = dir.join("held.txt");

        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                "exec 3> \"$1\"; echo ready; exec sleep 60",
                "_",
                held_file.to_str().expect("utf8 path"),
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn child holding file");

        let mut reader = BufReader::new(child.stdout.take().expect("child stdout"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("read readiness line");
        assert_eq!(line.trim(), "ready");

        let child_pid = child.id();
        let probe = NativeProcessProbe;
        probe.invalidate_cache();

        assert!(probe.is_pid_alive(child_pid));
        let live = probe.live_processes().expect("live_processes");
        assert!(
            live.iter().any(|p| p.pid == child_pid),
            "expected live_processes to include child pid {child_pid}"
        );

        let holders = probe.holders(&dir).expect("holders on temp dir");
        assert!(
            holders.iter().any(|h| h.pid == child_pid),
            "expected child pid {child_pid} to hold {}, got {holders:?}",
            dir.display()
        );

        let sibling_holders = probe.holders(&sibling).expect("holders on sibling");
        assert!(
            !sibling_holders.iter().any(|h| h.pid == child_pid),
            "sibling dir must not report child pid {child_pid}"
        );

        let _ = child.kill();
        let _ = child.wait();

        assert!(!probe.is_pid_alive(child_pid));
        let live_after = probe.live_processes().expect("live_processes after kill");
        assert!(
            !live_after.iter().any(|p| p.pid == child_pid),
            "dead pid {child_pid} must be absent from live_processes"
        );
        let holders_after = probe.holders(&dir).expect("holders after kill");
        assert!(
            !holders_after.iter().any(|h| h.pid == child_pid),
            "dead pid {child_pid} must not be reported as holder"
        );

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&sibling);
    }

    #[test]
    fn detects_child_with_cwd_in_temp_dir() {
        let dir = make_temp_dir("cwd");
        let mut child = Command::new("/bin/sh")
            .args([
                "-c",
                "cd \"$1\"; echo ready; exec sleep 60",
                "_",
                dir.to_str().expect("utf8 path"),
            ])
            .stdout(Stdio::piped())
            .spawn()
            .expect("spawn child with cwd");

        let mut reader = BufReader::new(child.stdout.take().expect("child stdout"));
        let mut line = String::new();
        reader.read_line(&mut line).expect("read readiness line");
        assert_eq!(line.trim(), "ready");

        let child_pid = child.id();
        let probe = NativeProcessProbe;
        probe.invalidate_cache();

        let holders = probe.holders(&dir).expect("holders on cwd dir");
        assert!(
            holders.iter().any(|h| h.pid == child_pid),
            "expected child pid {child_pid} with cwd {} to be reported, got {holders:?}",
            dir.display()
        );

        let _ = child.kill();
        let _ = child.wait();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dead_pid_is_reported_dead() {
        let mut child = Command::new("/bin/sh")
            .args(["-c", "true"])
            .spawn()
            .expect("spawn short-lived child");
        let dead_pid = child.id();
        let _ = child.wait();

        let probe = NativeProcessProbe;
        assert!(!probe.is_pid_alive(0));
        assert!(!probe.is_pid_alive(dead_pid));
        let live = probe.live_processes().expect("live_processes");
        assert!(!live.iter().any(|p| p.pid == dead_pid));
    }

    #[test]
    fn snapshot_cache_makes_repeated_queries_fast() {
        let dir = make_temp_dir("cache-speed");
        let probe = NativeProcessProbe;
        probe.invalidate_cache();

        let _ = probe.holders(&dir).expect("prime snapshot");

        let start = Instant::now();
        for i in 0..200 {
            let sub = dir.join(format!("entry-{i}"));
            let _ = probe.holders(&sub).expect("cached query");
        }
        let elapsed = start.elapsed();
        assert!(
            elapsed < Duration::from_secs(1),
            "200 cached holder queries took too long: {elapsed:?}"
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
