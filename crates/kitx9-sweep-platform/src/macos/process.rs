use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::io;
use std::mem::{size_of, zeroed};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use kitx9_sweep_core::HeldBy;
use kitx9_sweep_engine::ports::{PortError, PortResult, ProcessInfo, ProcessProbe};

/// `PROC_UID_ONLY` from `<sys/proc_info.h>`.
const PROC_UID_ONLY: u32 = 4;

/// `PROC_PIDFDVNODEPATHINFO` from `<sys/proc_info.h>`.
const PROC_PIDFDVNODEPATHINFO: libc::c_int = 2;

/// How long a process-table + open-file snapshot is reused across `holders`
/// calls during a single scan.
const SNAPSHOT_TTL: Duration = Duration::from_secs(2);

/// `struct proc_fileinfo` from `<sys/proc_info.h>`.
#[repr(C)]
struct ProcFileInfo {
    fi_openflags: u32,
    fi_status: u32,
    fi_offset: libc::off_t,
    fi_type: i32,
    fi_guardflags: u32,
}

/// `struct vnode_fdinfowithpath` from `<sys/proc_info.h>`.
#[repr(C)]
struct VnodeFdInfoWithPath {
    pfi: ProcFileInfo,
    pvip: libc::vnode_info_path,
}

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

/// Held-file detection with `libproc` (open files and working directories).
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
        let query = normalize_macos_path(path);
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
            if entry.paths.iter().any(|held| held.starts_with(&query))
                && is_pid_alive_raw(entry.pid)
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
        let pids = list_user_pids()?;
        let mut out = Vec::with_capacity(pids.len());
        for pid in pids {
            if let Some(name) = process_name(pid) {
                out.push(ProcessInfo { pid, name });
            } else if is_pid_alive_raw(pid) {
                out.push(ProcessInfo {
                    pid,
                    name: String::new(),
                });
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

fn list_user_pids() -> PortResult<Vec<u32>> {
    let uid = current_uid();
    // SAFETY: Passing a null buffer and size 0 queries the required byte size
    // for `proc_listpids`.
    let needed = unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, ptr::null_mut(), 0) };
    if needed < 0 {
        return Err(PortError::Io(format!(
            "proc_listpids size query failed: {}",
            io::Error::last_os_error()
        )));
    }
    if needed == 0 {
        return Ok(Vec::new());
    }

    let count = (needed as usize / size_of::<libc::pid_t>()) + 64;
    let mut buf: Vec<libc::pid_t> = vec![0; count];
    let byte_len = libc::c_int::try_from(buf.len() * size_of::<libc::pid_t>())
        .map_err(|_| PortError::Io("proc_listpids buffer size overflow".into()))?;

    // SAFETY: `buf` is a writable allocation of `byte_len` bytes.
    let filled =
        unsafe { libc::proc_listpids(PROC_UID_ONLY, uid, buf.as_mut_ptr().cast(), byte_len) };
    if filled < 0 {
        return Err(PortError::Io(format!(
            "proc_listpids failed: {}",
            io::Error::last_os_error()
        )));
    }

    let filled_count = (filled as usize / size_of::<libc::pid_t>()).min(buf.len());
    let mut seen = HashSet::with_capacity(filled_count);
    let mut pids = Vec::with_capacity(filled_count);
    for &raw_pid in &buf[..filled_count] {
        if raw_pid > 0 {
            let pid = raw_pid as u32;
            if seen.insert(pid) {
                pids.push(pid);
            }
        }
    }
    Ok(pids)
}

fn process_name(pid: u32) -> Option<String> {
    let raw_pid = libc::c_int::try_from(pid).ok()?;
    let mut buf = [0u8; 256];
    // SAFETY: `buf` is a writable buffer of `buf.len()` bytes; `proc_name`
    // writes at most `buffersize` bytes and returns the length written (or 0).
    let len = unsafe { libc::proc_name(raw_pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if len > 0 {
        let slice = &buf[..(len as usize).min(buf.len())];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        if end > 0 {
            return Some(String::from_utf8_lossy(&slice[..end]).into_owned());
        }
    }

    // Fallback to executable path basename when `proc_name` returns empty.
    let mut path_buf = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: `path_buf` is a writable buffer of `path_buf.len()` bytes.
    let path_len =
        unsafe { libc::proc_pidpath(raw_pid, path_buf.as_mut_ptr().cast(), path_buf.len() as u32) };
    if path_len > 0 {
        let slice = &path_buf[..(path_len as usize).min(path_buf.len())];
        let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
        if end > 0 {
            let path = PathBuf::from(OsString::from_vec(slice[..end].to_vec()));
            if let Some(file_name) = path.file_name() {
                return Some(file_name.to_string_lossy().into_owned());
            }
        }
    }

    None
}

fn process_cwd(pid: u32) -> Option<PathBuf> {
    let raw_pid = libc::c_int::try_from(pid).ok()?;
    // SAFETY: `libc::proc_vnodepathinfo` is a C POD struct where all-zero is
    // a valid bit pattern.
    let mut info: libc::proc_vnodepathinfo = unsafe { zeroed() };
    let expected = size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
    // SAFETY: `info` is a valid writable `proc_vnodepathinfo` of `expected` bytes.
    let ret = unsafe {
        libc::proc_pidinfo(
            raw_pid,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            (&raw mut info).cast(),
            expected,
        )
    };
    if ret != expected {
        return None;
    }
    extract_vip_path(&info.pvi_cdir.vip_path).map(|p| normalize_macos_path(&p))
}

fn process_open_vnodes(pid: u32) -> Vec<PathBuf> {
    let Ok(raw_pid) = libc::c_int::try_from(pid) else {
        return Vec::new();
    };
    // SAFETY: Passing a null buffer and size 0 queries the byte size needed
    // for `PROC_PIDLISTFDS`.
    let needed =
        unsafe { libc::proc_pidinfo(raw_pid, libc::PROC_PIDLISTFDS, 0, ptr::null_mut(), 0) };
    if needed <= 0 {
        return Vec::new();
    }

    let fd_size = size_of::<libc::proc_fdinfo>();
    let count = (needed as usize / fd_size) + 32;
    // SAFETY: `libc::proc_fdinfo` is a C POD struct of integers where all-zero
    // is a valid bit pattern.
    let zero_fd: libc::proc_fdinfo = unsafe { zeroed() };
    let mut fds = vec![zero_fd; count];
    let Ok(byte_len) = libc::c_int::try_from(fds.len() * fd_size) else {
        return Vec::new();
    };

    // SAFETY: `fds` is a writable allocation of `byte_len` bytes.
    let filled = unsafe {
        libc::proc_pidinfo(
            raw_pid,
            libc::PROC_PIDLISTFDS,
            0,
            fds.as_mut_ptr().cast(),
            byte_len,
        )
    };
    if filled <= 0 {
        return Vec::new();
    }

    let filled_count = (filled as usize / fd_size).min(fds.len());
    let expected = size_of::<VnodeFdInfoWithPath>() as libc::c_int;
    let mut paths = Vec::new();

    for fd in &fds[..filled_count] {
        if fd.proc_fdtype != libc::PROX_FDTYPE_VNODE as u32 {
            continue;
        }
        // SAFETY: `VnodeFdInfoWithPath` is a `#[repr(C)]` POD struct where
        // all-zero is a valid bit pattern.
        let mut info: VnodeFdInfoWithPath = unsafe { zeroed() };
        // SAFETY: `info` is a valid writable `VnodeFdInfoWithPath` of `expected` bytes.
        let ret = unsafe {
            libc::proc_pidfdinfo(
                raw_pid,
                fd.proc_fd,
                PROC_PIDFDVNODEPATHINFO,
                (&raw mut info).cast(),
                expected,
            )
        };
        if ret == expected {
            if let Some(p) = extract_vip_path(&info.pvip.vip_path) {
                paths.push(normalize_macos_path(&p));
            }
        }
    }

    paths
}

fn extract_vip_path(vip_path: &[[libc::c_char; 32]; 32]) -> Option<PathBuf> {
    let bytes: Vec<u8> = vip_path
        .iter()
        .flatten()
        .map(|&c| c as u8)
        .take_while(|&b| b != 0)
        .collect();
    if bytes.is_empty() {
        return None;
    }
    Some(PathBuf::from(OsString::from_vec(bytes)))
}

/// Lexically normalizes macOS root system aliases (`/private/var`,
/// `/private/tmp`, `/private/etc`) without touching the filesystem or
/// following any symlinks.
fn normalize_macos_path(path: &Path) -> PathBuf {
    for (private, alias) in [
        ("/private/var", "/var"),
        ("/private/tmp", "/tmp"),
        ("/private/etc", "/etc"),
    ] {
        if let Ok(rest) = path.strip_prefix(private) {
            return if rest.as_os_str().is_empty() {
                PathBuf::from(alias)
            } else {
                Path::new(alias).join(rest)
            };
        }
    }
    path.to_path_buf()
}

fn capture_snapshot() -> PortResult<Vec<ProcessEntry>> {
    let pids = list_user_pids()?;
    let mut entries = Vec::with_capacity(pids.len());
    let mut unique_paths: HashMap<u32, HashSet<PathBuf>> = HashMap::new();

    for pid in pids {
        let Some(name) = process_name(pid) else {
            continue;
        };
        let path_set = unique_paths.entry(pid).or_default();
        if let Some(cwd) = process_cwd(pid) {
            path_set.insert(cwd);
        }
        for p in process_open_vnodes(pid) {
            path_set.insert(p);
        }
        if let Some(paths) = unique_paths.remove(&pid) {
            if !paths.is_empty() {
                entries.push(ProcessEntry {
                    pid,
                    name,
                    paths: paths.into_iter().collect(),
                });
            }
        }
    }

    Ok(entries)
}

#[cfg(test)]
mod tests {
    use std::fs;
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
    fn normalize_macos_aliases_lexically() {
        assert_eq!(
            normalize_macos_path(Path::new("/private/var/folders/aa/bb")),
            PathBuf::from("/var/folders/aa/bb")
        );
        assert_eq!(
            normalize_macos_path(Path::new("/private/tmp/work")),
            PathBuf::from("/tmp/work")
        );
        assert_eq!(
            normalize_macos_path(Path::new("/private/tmp")),
            PathBuf::from("/tmp")
        );
        assert_eq!(
            normalize_macos_path(Path::new("/Users/me/cache")),
            PathBuf::from("/Users/me/cache")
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
                "exec 3> \"$1\"; echo ready; exec /bin/sleep 60",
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

        // Sibling directory with shared string prefix must not match.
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
                "cd \"$1\"; echo ready; exec /bin/sleep 60",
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

        // Prime the snapshot once.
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
