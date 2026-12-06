use std::collections::BTreeMap;
use std::ffi::OsString;
use std::mem::{MaybeUninit, size_of};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use kitx9_sweep_core::HeldBy;
use kitx9_sweep_engine::ports::{
    EntryKind, FileSystem, PortError, PortResult, ProcessInfo, ProcessProbe,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_LOCK_VIOLATION, ERROR_MORE_DATA,
    ERROR_NO_MORE_FILES, ERROR_SHARING_VIOLATION, ERROR_SUCCESS, GetLastError, HANDLE,
    INVALID_HANDLE_VALUE, MAX_PATH, STILL_ACTIVE, WAIT_TIMEOUT,
};
use windows_sys::Win32::Security::{
    EqualSid, GetTokenInformation, PSID, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_OPEN_REPARSE_POINT, FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic,
    FindExSearchNameMatch, FindFirstFileExW, FindNextFileW, GetFullPathNameW, OPEN_EXISTING,
    WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources,
    RmStartSession,
};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, OpenProcess, OpenProcessToken,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};

use super::fs::{NativeFileSystem, to_extended_wide};

const RM_BATCH_SIZE: usize = 256;
const RM_MAX_RETRIES: usize = 5;

/// Held-file detection with the Restart Manager (`RmGetList`) and current-user
/// process enumeration via ToolHelp32.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeProcessProbe;

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a valid Win32 handle owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

struct RmSession(u32);

impl Drop for RmSession {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a Restart Manager session handle started by `RmStartSession`.
        unsafe {
            RmEndSession(self.0);
        }
    }
}

struct TokenUserBuf {
    // Backing buffer must remain alive while `sid` is used.
    _buf: Vec<u8>,
    sid: PSID,
}

fn utf16_cstr_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

/// Converts `path` into a NUL-terminated UTF-16 path suitable for Restart Manager.
///
/// Restart Manager matches standard absolute paths (`C:\...`) more reliably than
/// `\\?\` paths when under `MAX_PATH`, so we use the standard normalized path
/// unless it exceeds `MAX_PATH`.
fn to_rm_wide(path: &Path) -> PortResult<Vec<u16>> {
    let mut input: Vec<u16> = path.as_os_str().encode_wide().collect();
    if input.is_empty() {
        return Err(PortError::NotFound(String::new()));
    }
    input.push(0);

    // SAFETY: `input` is NUL-terminated; passing null queries the required buffer size.
    let required = unsafe { GetFullPathNameW(input.as_ptr(), 0, null_mut(), null_mut()) };
    if required == 0 {
        return to_extended_wide(path);
    }

    if (required as usize) >= (MAX_PATH as usize) {
        return to_extended_wide(path);
    }

    let mut full = vec![0u16; required as usize];
    // SAFETY: `full` has capacity `required` UTF-16 code units.
    let written = unsafe {
        GetFullPathNameW(
            input.as_ptr(),
            full.len() as u32,
            full.as_mut_ptr(),
            null_mut(),
        )
    };
    if written == 0 || (written as usize) >= full.len() {
        return to_extended_wide(path);
    }
    full.truncate(written as usize);
    full.push(0);
    Ok(full)
}

struct OwnedFindHandle(HANDLE);

impl Drop for OwnedFindHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a valid FindFirstFileExW search handle owned by this guard.
            unsafe {
                FindClose(self.0);
            }
        }
    }
}

/// Fast sharing-mode pre-filter: tries opening `path` with `DELETE` access and
/// `dwShareMode = 0` (exclusive, without `FILE_FLAG_DELETE_ON_CLOSE`, so nothing
/// is modified). Using `DELETE` instead of `FILE_READ_DATA` avoids triggering
/// antivirus read-on-open scanning while still returning `ERROR_SHARING_VIOLATION`
/// whenever any process holds an open handle to the file.
fn is_file_possibly_held(path: &Path) -> bool {
    let Ok(wide) = to_extended_wide(path) else {
        return false;
    };
    // SAFETY: `wide` is NUL-terminated UTF-16; all pointer parameters are valid or null.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            DELETE,
            0,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if raw != INVALID_HANDLE_VALUE {
        let _handle = OwnedHandle(raw);
        return false;
    }
    // SAFETY: `GetLastError` reads the calling thread's last-error code.
    let err = unsafe { GetLastError() };
    matches!(err, ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
}

fn is_dot_or_dotdot(name: &[u16]) -> bool {
    const DOT: u16 = b'.' as u16;
    name == [DOT] || name == [DOT, DOT]
}

fn to_find_pattern(dir: &Path) -> PortResult<Vec<u16>> {
    let mut wide = to_extended_wide(dir)?;
    wide.pop();
    if wide.last().copied() != Some(b'\\' as u16) {
        wide.push(b'\\' as u16);
    }
    wide.push(b'*' as u16);
    wide.push(0);
    Ok(wide)
}

/// Collects regular files at or under `path` that appear to be held open by
/// another process, without ever following symlinks, junctions, or reparse points.
fn collect_possibly_held_files(path: &Path) -> PortResult<Vec<PathBuf>> {
    let fs = NativeFileSystem;
    let meta = match fs.symlink_metadata(path) {
        Ok(m) => m,
        Err(PortError::NotFound(_)) => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };

    match meta.kind {
        EntryKind::File => {
            if is_file_possibly_held(path) {
                Ok(vec![path.to_path_buf()])
            } else {
                Ok(Vec::new())
            }
        }
        EntryKind::Link | EntryKind::Other => Ok(Vec::new()),
        EntryKind::Dir => {
            let mut held_candidates = Vec::new();
            let mut stack = vec![path.to_path_buf()];
            while let Some(dir) = stack.pop() {
                let Ok(pattern) = to_find_pattern(&dir) else {
                    continue;
                };
                let mut find_data = MaybeUninit::<WIN32_FIND_DATAW>::uninit();
                // SAFETY: `pattern` is NUL-terminated UTF-16 and `find_data` is a valid out buffer.
                let raw_find = unsafe {
                    FindFirstFileExW(
                        pattern.as_ptr(),
                        FindExInfoBasic,
                        find_data.as_mut_ptr().cast(),
                        FindExSearchNameMatch,
                        null(),
                        FIND_FIRST_EX_LARGE_FETCH,
                    )
                };
                if raw_find == INVALID_HANDLE_VALUE {
                    // SAFETY: `GetLastError` reads the calling thread's last-error code.
                    let err = unsafe { GetLastError() };
                    if err == ERROR_FILE_NOT_FOUND || err == ERROR_ACCESS_DENIED {
                        continue;
                    }
                    continue;
                }
                let find_handle = OwnedFindHandle(raw_find);
                // SAFETY: `FindFirstFileExW` succeeded and initialized `find_data`.
                let mut data = unsafe { find_data.assume_init() };

                loop {
                    let name_len = data
                        .cFileName
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(data.cFileName.len());
                    let name_slice = &data.cFileName[..name_len];

                    if !is_dot_or_dotdot(name_slice) {
                        let attrs = data.dwFileAttributes;
                        // Never follow symlinks, junctions, or other reparse points.
                        if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) == 0 {
                            let child_path = dir.join(OsString::from_wide(name_slice));
                            if (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0 {
                                stack.push(child_path);
                            } else if is_file_possibly_held(&child_path) {
                                held_candidates.push(child_path);
                            }
                        }
                    }

                    // SAFETY: `find_handle.0` is a valid search handle and `data` is writable.
                    let has_next = unsafe { FindNextFileW(find_handle.0, &mut data) };
                    if has_next == 0 {
                        // SAFETY: `GetLastError` reads the calling thread's last-error code.
                        let _ = unsafe { GetLastError() == ERROR_NO_MORE_FILES };
                        break;
                    }
                }
            }
            Ok(held_candidates)
        }
    }
}

fn query_process_image_basename(pid: u32) -> Option<String> {
    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` has no memory-safety preconditions.
    let raw = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if raw.is_null() {
        return None;
    }
    let handle = OwnedHandle(raw);

    let mut buf = vec![0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: `handle.0` is a valid process handle and `buf` has capacity `len`.
    let ok = unsafe { QueryFullProcessImageNameW(handle.0, 0, buf.as_mut_ptr(), &mut len) };
    if ok == 0 {
        return None;
    }
    let full = String::from_utf16_lossy(&buf[..len as usize]);
    Path::new(&full)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .or(Some(full))
}

fn token_user_sid(process_handle: HANDLE) -> Option<TokenUserBuf> {
    let mut raw_token: HANDLE = null_mut();
    // SAFETY: `process_handle` is a valid process handle and `raw_token` is a valid out pointer.
    let ok = unsafe { OpenProcessToken(process_handle, TOKEN_QUERY, &mut raw_token) };
    if ok == 0 || raw_token.is_null() {
        return None;
    }
    let token = OwnedHandle(raw_token);

    let mut needed: u32 = 0;
    // SAFETY: Passing null buffer queries the required byte length for `TokenUser`.
    unsafe {
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return None;
    }

    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` is allocated with `needed` bytes and `TokenUser` writes a `TOKEN_USER` struct.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 || (needed as usize) < size_of::<TOKEN_USER>() {
        return None;
    }

    // SAFETY: `GetTokenInformation` succeeded and initialized `TOKEN_USER` at the start of `buf`.
    let sid = unsafe { (*(buf.as_ptr().cast::<TOKEN_USER>())).User.Sid };
    Some(TokenUserBuf { _buf: buf, sid })
}

/// Checks whether a Windows process with `pid` is currently alive.
pub(crate) fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    // SAFETY: `OpenProcess` has no memory-safety preconditions.
    let raw = unsafe {
        OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
            0,
            pid,
        )
    };
    if raw.is_null() {
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let err = unsafe { GetLastError() };
        // Access denied means the process exists (e.g. elevated/system) and is alive.
        return err == ERROR_ACCESS_DENIED;
    }
    let handle = OwnedHandle(raw);
    // SAFETY: `handle.0` is a valid process handle with `SYNCHRONIZE` access.
    unsafe { WaitForSingleObject(handle.0, 0) == WAIT_TIMEOUT }
}

impl ProcessProbe for NativeProcessProbe {
    fn holders(&self, path: &Path) -> PortResult<Vec<HeldBy>> {
        let files = collect_possibly_held_files(path)?;
        if files.is_empty() {
            return Ok(Vec::new());
        }

        let mut session_handle: u32 = 0;
        let mut session_key = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        // SAFETY: `session_handle` and `session_key` are valid writable buffers.
        let status = unsafe { RmStartSession(&mut session_handle, 0, session_key.as_mut_ptr()) };
        if status != ERROR_SUCCESS {
            return Err(PortError::Io(format!(
                "RmStartSession failed: {}",
                std::io::Error::from_raw_os_error(status as i32)
            )));
        }
        let session = RmSession(session_handle);

        for chunk in files.chunks(RM_BATCH_SIZE) {
            let mut wide_paths: Vec<Vec<u16>> = Vec::with_capacity(chunk.len());
            for file in chunk {
                if let Ok(wide) = to_rm_wide(file) {
                    wide_paths.push(wide);
                }
            }
            if wide_paths.is_empty() {
                continue;
            }
            let ptrs: Vec<*const u16> = wide_paths.iter().map(|w| w.as_ptr()).collect();
            // SAFETY: `session.0` is an active RM session; `ptrs` points to NUL-terminated UTF-16
            // strings that live for the duration of this call.
            let reg_status = unsafe {
                RmRegisterResources(
                    session.0,
                    ptrs.len() as u32,
                    ptrs.as_ptr(),
                    0,
                    null(),
                    0,
                    null(),
                )
            };
            if reg_status != ERROR_SUCCESS {
                return Err(PortError::Io(format!(
                    "RmRegisterResources failed: {}",
                    std::io::Error::from_raw_os_error(reg_status as i32)
                )));
            }
        }

        let mut holders_by_pid: BTreeMap<u32, String> = BTreeMap::new();
        let mut proc_info_needed: u32 = 0;
        let mut proc_info_count: u32 = 0;
        let mut reboot_reasons: u32 = 0;

        // First probe with a zero-length buffer to learn how many entries exist.
        // SAFETY: `proc_info_count == 0` with a null `rgAffectedApps` pointer is documented by Win32.
        let mut list_status = unsafe {
            RmGetList(
                session.0,
                &mut proc_info_needed,
                &mut proc_info_count,
                null_mut(),
                &mut reboot_reasons,
            )
        };

        if list_status == ERROR_SUCCESS {
            return Ok(Vec::new());
        }

        for _ in 0..RM_MAX_RETRIES {
            if list_status != ERROR_MORE_DATA {
                return Err(PortError::Io(format!(
                    "RmGetList failed: {}",
                    std::io::Error::from_raw_os_error(list_status as i32)
                )));
            }

            let capacity = (proc_info_needed as usize).saturating_add(8);
            let mut infos: Vec<RM_PROCESS_INFO> = vec![
                    // SAFETY: `RM_PROCESS_INFO` is a plain C struct where all-zero is valid.
                    unsafe { MaybeUninit::<RM_PROCESS_INFO>::zeroed().assume_init() };
                    capacity
                ];
            proc_info_count = infos.len() as u32;

            // SAFETY: `infos` has `proc_info_count` elements of `RM_PROCESS_INFO`.
            list_status = unsafe {
                RmGetList(
                    session.0,
                    &mut proc_info_needed,
                    &mut proc_info_count,
                    infos.as_mut_ptr(),
                    &mut reboot_reasons,
                )
            };

            if list_status == ERROR_SUCCESS {
                for info in &infos[..proc_info_count as usize] {
                    let pid = info.Process.dwProcessId;
                    if !is_pid_alive(pid) {
                        continue;
                    }
                    let mut name = utf16_cstr_to_string(&info.strAppName);
                    if name.is_empty() {
                        name = query_process_image_basename(pid).unwrap_or_else(|| pid.to_string());
                    }
                    holders_by_pid.entry(pid).or_insert(name);
                }
                break;
            }
        }

        if list_status != ERROR_SUCCESS {
            return Err(PortError::Io(format!(
                "RmGetList did not converge: {}",
                std::io::Error::from_raw_os_error(list_status as i32)
            )));
        }

        Ok(holders_by_pid
            .into_iter()
            .map(|(pid, name)| HeldBy { pid, name })
            .collect())
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        // SAFETY: `GetCurrentProcess` returns a pseudo-handle to the current process.
        let current_proc = unsafe { GetCurrentProcess() };
        let current_user = token_user_sid(current_proc).ok_or_else(|| {
            // SAFETY: `GetLastError` reads the calling thread's last-error code.
            let err = unsafe { GetLastError() };
            PortError::Io(format!(
                "failed to read current user SID: {}",
                std::io::Error::from_raw_os_error(err as i32)
            ))
        })?;

        // SAFETY: `CreateToolhelp32Snapshot` with `TH32CS_SNAPPROCESS` has no pointer preconditions.
        let raw_snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
        if raw_snap == INVALID_HANDLE_VALUE {
            // SAFETY: `GetLastError` reads the calling thread's last-error code.
            let err = unsafe { GetLastError() };
            return Err(PortError::Io(format!(
                "CreateToolhelp32Snapshot failed: {}",
                std::io::Error::from_raw_os_error(err as i32)
            )));
        }
        let snap = OwnedHandle(raw_snap);

        // SAFETY: `PROCESSENTRY32W` is a plain C struct; `dwSize` is initialized before use.
        let mut entry: PROCESSENTRY32W = unsafe { MaybeUninit::zeroed().assume_init() };
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

        // SAFETY: `snap.0` is a valid snapshot handle and `entry.dwSize` is set.
        if unsafe { Process32FirstW(snap.0, &mut entry) } == 0 {
            return Ok(Vec::new());
        }

        let mut out = Vec::new();
        loop {
            let pid = entry.th32ProcessID;
            if pid != 0 {
                // SAFETY: `OpenProcess` has no memory-safety preconditions.
                let raw_proc = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
                if !raw_proc.is_null() {
                    let proc_handle = OwnedHandle(raw_proc);
                    let mut exit_code: u32 = 0;
                    // SAFETY: `proc_handle.0` is a valid process handle and `exit_code` is writable.
                    let alive = unsafe { GetExitCodeProcess(proc_handle.0, &mut exit_code) } != 0
                        && exit_code == STILL_ACTIVE as u32;

                    if alive
                        && let Some(proc_user) = token_user_sid(proc_handle.0)
                        // SAFETY: Both SIDs come from successful `GetTokenInformation(TokenUser)` calls
                        // whose backing buffers are still alive.
                        && unsafe { EqualSid(proc_user.sid, current_user.sid) } != 0
                    {
                        out.push(ProcessInfo {
                            pid,
                            name: utf16_cstr_to_string(&entry.szExeFile),
                        });
                    }
                }
            }

            // SAFETY: `snap.0` is a valid snapshot handle and `entry` is a valid `PROCESSENTRY32W`.
            if unsafe { Process32NextW(snap.0, &mut entry) } == 0 {
                break;
            }
        }

        out.sort_by_key(|p| p.pid);
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-winproc-{label}-{}-{n}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct ChildGuard(Option<Child>);

    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(mut child) = self.0.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }

    /// Spawns a child PowerShell process that holds `file` open until its stdin is closed.
    fn spawn_file_holder(file: &Path) -> ChildGuard {
        let script = r#"
$fs = [System.IO.File]::Open($env:KITX9_HOLD_FILE, [System.IO.FileMode]::Open, [System.IO.FileAccess]::ReadWrite, [System.IO.FileShare]::ReadWrite)
[Console]::Out.WriteLine('READY')
[Console]::Out.Flush()
[Console]::In.ReadLine() | Out-Null
$fs.Close()
"#;
        let mut child = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .env("KITX9_HOLD_FILE", file)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn powershell holder");

        let stdout = child.stdout.take().expect("child stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).expect("read READY line");
        assert_eq!(line.trim(), "READY", "holder did not signal READY");

        ChildGuard(Some(child))
    }

    #[test]
    fn file_held_open_by_child_process_is_reported() {
        let dir = TempDir::new("holder");
        let file = dir.path.join("held.txt");
        fs::write(&file, b"locked by child").unwrap();

        let mut holder = spawn_file_holder(&file);
        let child_pid = holder.0.as_ref().unwrap().id();

        assert!(is_pid_alive(child_pid), "child pid should be alive");

        let probe = NativeProcessProbe;

        // Probing the parent directory reports the child holding the file inside it.
        let dir_holders = probe.holders(&dir.path).unwrap();
        assert!(
            dir_holders.iter().any(|h| h.pid == child_pid),
            "expected pid {child_pid} in directory holders: {dir_holders:?}"
        );

        // Probing the file directly also reports the child.
        let file_holders = probe.holders(&file).unwrap();
        assert!(
            file_holders.iter().any(|h| h.pid == child_pid),
            "expected pid {child_pid} in file holders: {file_holders:?}"
        );

        // Release the child cleanly and wait for exit.
        {
            let child = holder.0.as_mut().unwrap();
            if let Some(mut stdin) = child.stdin.take() {
                let _ = writeln!(stdin, "GO");
            }
            let status = child.wait().expect("wait for child");
            assert!(status.success(), "child exited with {status}");
        }
        holder.0 = None;

        assert!(
            !is_pid_alive(child_pid),
            "child pid should not be alive after exit"
        );

        let after = probe.holders(&dir.path).unwrap();
        assert!(
            !after.iter().any(|h| h.pid == child_pid),
            "exited pid {child_pid} still reported: {after:?}"
        );
    }

    #[test]
    fn live_processes_includes_current_process() {
        let probe = NativeProcessProbe;
        let procs = probe.live_processes().unwrap();
        let my_pid = std::process::id();
        let me = procs.iter().find(|p| p.pid == my_pid);
        assert!(
            me.is_some(),
            "current pid {my_pid} missing from live_processes ({} entries)",
            procs.len()
        );
        assert!(!me.unwrap().name.is_empty());
        assert!(is_pid_alive(my_pid));
    }

    #[test]
    fn holders_on_missing_or_empty_dir_returns_empty() {
        let dir = TempDir::new("empty");
        let probe = NativeProcessProbe;
        assert!(probe.holders(&dir.path).unwrap().is_empty());
        assert!(
            probe
                .holders(&dir.path.join("nonexistent"))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn holders_does_not_follow_junction() {
        let outside = TempDir::new("proc-outside");
        let outside_file = outside.path.join("held.txt");
        fs::write(&outside_file, b"outside").unwrap();

        let root = TempDir::new("proc-root");
        let junction = root.path.join("outside-link");
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &junction.to_string_lossy(),
                &outside.path.to_string_lossy(),
            ])
            .status()
            .expect("run mklink /J");
        assert!(status.success(), "mklink /J failed");

        let holder = spawn_file_holder(&outside_file);
        let child_pid = holder.0.as_ref().unwrap().id();

        let probe = NativeProcessProbe;
        let root_holders = probe.holders(&root.path).unwrap();
        assert!(
            !root_holders.iter().any(|h| h.pid == child_pid),
            "holders followed junction into outside dir: {root_holders:?}"
        );

        drop(holder);
        fs::remove_dir(&junction).unwrap();
    }
}
