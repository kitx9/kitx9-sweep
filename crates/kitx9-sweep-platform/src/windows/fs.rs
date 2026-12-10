use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::mem::{MaybeUninit, size_of};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use kitx9_sweep_core::{FileIdentity, Timestamp};
use kitx9_sweep_engine::ports::{DirEntry, EntryKind, FileSystem, FsMeta, PortError, PortResult};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_BAD_NETPATH, ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME,
    ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, ERROR_PRIVILEGE_NOT_HELD, FILETIME, GetLastError,
    HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CreateFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_STANDARD_INFO, FILE_TYPE_DISK,
    FIND_FIRST_EX_LARGE_FETCH, FileStandardInfo, FindClose, FindExInfoBasic, FindExSearchNameMatch,
    FindFirstFileExW, FindNextFileW, GetDiskFreeSpaceExW, GetFileInformationByHandle,
    GetFileInformationByHandleEx, GetFileType, GetFullPathNameW, OPEN_EXISTING, WIN32_FIND_DATAW,
};

/// 100-nanosecond intervals between 1601-01-01T00:00:00Z and 1970-01-01T00:00:00Z.
const WINDOWS_TO_UNIX_EPOCH_TICKS: i128 = 116_444_736_000_000_000;

/// Directory walking without following junctions or reparse points, with `\\?\`
/// long paths; identity is volume serial + file index with the link count.
///
/// Never follows symlinks, junctions or reparse points (see the
/// `FileSystem` port contract).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeFileSystem;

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

/// Creates `dir` and missing parents for private state. An existing `dir`
/// that is a symlink, junction or other reparse point is refused.
pub fn create_private_dir(dir: &Path) -> PortResult<()> {
    match fs::symlink_metadata(dir) {
        Ok(m) if is_reparse_point(&m) => {
            return Err(PortError::IsLink(dir.display().to_string()));
        }
        Ok(m) if m.is_dir() => return Ok(()),
        Ok(_) => return Err(PortError::Io(format!("not a directory: {}", dir.display()))),
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(std_err(dir, e)),
    }
    fs::create_dir_all(dir).map_err(|e| std_err(dir, e))
}

/// Opens `path` for appending, creating it if missing. The file is opened
/// with `FILE_FLAG_OPEN_REPARSE_POINT`, so a symlink, junction or other
/// reparse point at `path` is never followed; the handle then names the
/// link itself, and that is refused.
pub fn open_private_append(path: &Path) -> PortResult<File> {
    let file = OpenOptions::new()
        .append(true)
        .create(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|e| std_err(path, e))?;
    let meta = file.metadata().map_err(|e| std_err(path, e))?;
    if is_reparse_point(&meta) {
        return Err(PortError::IsLink(path.display().to_string()));
    }
    Ok(file)
}

/// Opens (creating it if missing) the lock file at `path` and takes an
/// exclusive `LockFileEx` lock on it without waiting. The file is opened with
/// `FILE_FLAG_OPEN_REPARSE_POINT`, so a link at `path` is refused rather than
/// followed. The lock belongs to the returned handle: dropping it, or the
/// process dying, releases it. Returns [`PortError::Locked`] when another
/// handle holds the lock.
pub fn lock_exclusive(path: &Path) -> PortResult<File> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::ERROR_LOCK_VIOLATION;
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx,
    };
    use windows_sys::Win32::System::IO::OVERLAPPED;

    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|e| std_err(path, e))?;
    let meta = file.metadata().map_err(|e| std_err(path, e))?;
    if is_reparse_point(&meta) {
        return Err(PortError::IsLink(path.display().to_string()));
    }
    // SAFETY: an all-zero OVERLAPPED is valid (offset 0, no event).
    let mut overlapped: OVERLAPPED = unsafe { std::mem::zeroed() };
    // SAFETY: the handle is valid for the lifetime of `file`; `overlapped`
    // outlives the call, which completes synchronously with
    // LOCKFILE_FAIL_IMMEDIATELY.
    let ok = unsafe {
        LockFileEx(
            file.as_raw_handle(),
            LOCKFILE_EXCLUSIVE_LOCK | LOCKFILE_FAIL_IMMEDIATELY,
            0,
            1,
            0,
            &mut overlapped,
        )
    };
    if ok != 0 {
        return Ok(file);
    }
    // SAFETY: plain thread-local error read.
    let code = unsafe { GetLastError() };
    if code == ERROR_LOCK_VIOLATION {
        Err(PortError::Locked(path.display().to_string()))
    } else {
        Err(std_err(
            path,
            std::io::Error::from_raw_os_error(code as i32),
        ))
    }
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn std_err(path: &Path, e: std::io::Error) -> PortError {
    let p = path.display().to_string();
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(p),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(p),
        _ => PortError::Io(format!("{p}: {e}")),
    }
}

fn win32_error_to_port(path: &Path, code: u32) -> PortError {
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME | ERROR_BAD_NETPATH => {
            PortError::NotFound(path.display().to_string())
        }
        ERROR_ACCESS_DENIED | ERROR_PRIVILEGE_NOT_HELD => {
            PortError::PermissionDenied(path.display().to_string())
        }
        _ => PortError::Io(format!(
            "{}: {}",
            path.display(),
            std::io::Error::from_raw_os_error(code as i32)
        )),
    }
}

fn last_error(path: &Path) -> PortError {
    // SAFETY: `GetLastError` reads the calling thread's last-error code with no preconditions.
    let code = unsafe { GetLastError() };
    win32_error_to_port(path, code)
}

fn starts_with_prefix(wide: &[u16], prefix: &[u16]) -> bool {
    wide.len() >= prefix.len() && &wide[..prefix.len()] == prefix
}

fn strip_trailing_backslash(wide: &mut Vec<u16>) {
    const BACKSLASH: u16 = b'\\' as u16;
    const COLON: u16 = b':' as u16;

    // Preserve drive roots (`X:\` and `\\?\X:\`) and minimal UNC prefixes.
    while wide.len() > 1 && *wide.last().unwrap() == BACKSLASH {
        let len = wide.len();
        // `X:\`
        if len == 3 && wide[1] == COLON {
            break;
        }
        // `\\?\X:\`
        if len == 7 && wide[5] == COLON && wide[0] == BACKSLASH && wide[1] == BACKSLASH {
            break;
        }
        wide.pop();
    }
}

/// Converts `path` into a NUL-terminated UTF-16 extended-length path (`\\?\...`)
/// without touching the filesystem or resolving symlinks/junctions.
pub(crate) fn to_extended_wide(path: &Path) -> PortResult<Vec<u16>> {
    const EXTENDED_PREFIX: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];
    const DEVICE_PREFIX: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'.' as u16, b'\\' as u16];
    const UNC_PREFIX: [u16; 2] = [b'\\' as u16, b'\\' as u16];
    const EXTENDED_UNC_PREFIX: [u16; 8] = [
        b'\\' as u16,
        b'\\' as u16,
        b'?' as u16,
        b'\\' as u16,
        b'U' as u16,
        b'N' as u16,
        b'C' as u16,
        b'\\' as u16,
    ];

    let raw: Vec<u16> = path.as_os_str().encode_wide().collect();
    if raw.is_empty() {
        return Err(PortError::NotFound(String::new()));
    }

    if starts_with_prefix(&raw, &EXTENDED_PREFIX) || starts_with_prefix(&raw, &DEVICE_PREFIX) {
        let mut out = raw;
        strip_trailing_backslash(&mut out);
        out.push(0);
        return Ok(out);
    }

    let mut input = raw;
    input.push(0);

    // `GetFullPathNameW` performs purely lexical normalization (resolving relative paths,
    // `.` and `..`, and `/` -> `\`) without touching disk or following reparse points.
    // SAFETY: `input` is NUL-terminated; passing a null buffer queries the required length.
    let required = unsafe { GetFullPathNameW(input.as_ptr(), 0, null_mut(), null_mut()) };
    if required == 0 {
        return Err(last_error(path));
    }

    let mut full = vec![0u16; required as usize];
    // SAFETY: `full` has capacity `required` UTF-16 code units as reported by `GetFullPathNameW`.
    let written = unsafe {
        GetFullPathNameW(
            input.as_ptr(),
            full.len() as u32,
            full.as_mut_ptr(),
            null_mut(),
        )
    };
    if written == 0 || written as usize >= full.len() {
        return Err(last_error(path));
    }
    full.truncate(written as usize);
    strip_trailing_backslash(&mut full);

    let mut out = if starts_with_prefix(&full, &EXTENDED_PREFIX)
        || starts_with_prefix(&full, &DEVICE_PREFIX)
    {
        full
    } else if starts_with_prefix(&full, &UNC_PREFIX) {
        let mut buf = Vec::with_capacity(EXTENDED_UNC_PREFIX.len() + full.len() - 2 + 1);
        buf.extend_from_slice(&EXTENDED_UNC_PREFIX);
        buf.extend_from_slice(&full[2..]);
        buf
    } else {
        let mut buf = Vec::with_capacity(EXTENDED_PREFIX.len() + full.len() + 1);
        buf.extend_from_slice(&EXTENDED_PREFIX);
        buf.extend_from_slice(&full);
        buf
    };
    out.push(0);
    Ok(out)
}

fn to_extended_wide_pattern(dir: &Path) -> PortResult<Vec<u16>> {
    let mut wide = to_extended_wide(dir)?;
    // Remove NUL terminator.
    wide.pop();
    if wide.last().copied() != Some(b'\\' as u16) {
        wide.push(b'\\' as u16);
    }
    wide.push(b'*' as u16);
    wide.push(0);
    Ok(wide)
}

fn filetime_to_timestamp(ft: FILETIME) -> Timestamp {
    let ticks = ((u64::from(ft.dwHighDateTime)) << 32) | u64::from(ft.dwLowDateTime);
    let unix_ticks = i128::from(ticks) - WINDOWS_TO_UNIX_EPOCH_TICKS;
    let unix_ms = unix_ticks.div_euclid(10_000);
    Timestamp::from_unix_ms(unix_ms.clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64)
}

fn query_allocated_bytes(handle: HANDLE, fallback_size: u64) -> u64 {
    let mut std_info = MaybeUninit::<FILE_STANDARD_INFO>::uninit();
    // SAFETY: `handle` is an open file handle; `std_info` is a valid buffer of `FILE_STANDARD_INFO` size.
    let ok = unsafe {
        GetFileInformationByHandleEx(
            handle,
            FileStandardInfo,
            std_info.as_mut_ptr().cast(),
            size_of::<FILE_STANDARD_INFO>() as u32,
        )
    };
    if ok != 0 {
        // SAFETY: `GetFileInformationByHandleEx` succeeded and initialized `std_info`.
        let info = unsafe { std_info.assume_init() };
        u64::try_from(info.AllocationSize).unwrap_or(0)
    } else {
        fallback_size
    }
}

fn is_dot_or_dotdot(name: &[u16]) -> bool {
    const DOT: u16 = b'.' as u16;
    name == [DOT] || name == [DOT, DOT]
}

impl FileSystem for NativeFileSystem {
    fn symlink_metadata(&self, path: &Path) -> PortResult<FsMeta> {
        let wide = to_extended_wide(path)?;

        // `dwDesiredAccess = 0` queries metadata without requiring read/write access,
        // so locked files can still be inspected. `FILE_FLAG_OPEN_REPARSE_POINT`
        // guarantees symlinks, junctions, and other reparse points are never followed.
        // SAFETY: `wide` is NUL-terminated UTF-16; all pointer parameters are valid or null.
        let raw_handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                null_mut(),
            )
        };
        if raw_handle == INVALID_HANDLE_VALUE {
            return Err(last_error(path));
        }
        let handle = OwnedHandle(raw_handle);

        let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // SAFETY: `handle.0` is a valid open handle and `info` is a valid output buffer.
        let ok = unsafe { GetFileInformationByHandle(handle.0, info.as_mut_ptr()) };
        if ok == 0 {
            return Err(last_error(path));
        }
        // SAFETY: `GetFileInformationByHandle` succeeded and initialized `info`.
        let info = unsafe { info.assume_init() };

        let attrs = info.dwFileAttributes;
        let kind = if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            EntryKind::Link
        } else if (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0 {
            EntryKind::Dir
        } else {
            // SAFETY: `handle.0` is a valid open handle.
            let file_type = unsafe { GetFileType(handle.0) };
            if file_type == FILE_TYPE_DISK {
                EntryKind::File
            } else {
                EntryKind::Other
            }
        };

        let size = if kind == EntryKind::File {
            (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow)
        } else {
            0
        };

        let allocated = if kind == EntryKind::File {
            query_allocated_bytes(handle.0, size)
        } else {
            0
        };

        let identity = FileIdentity {
            device: u64::from(info.dwVolumeSerialNumber),
            inode: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            nlink: u64::from(info.nNumberOfLinks),
            size,
            mtime: filetime_to_timestamp(info.ftLastWriteTime),
        };

        Ok(FsMeta {
            kind,
            identity,
            allocated,
        })
    }

    fn read_dir(&self, path: &Path) -> PortResult<Vec<DirEntry>> {
        let meta = self.symlink_metadata(path)?;
        match meta.kind {
            EntryKind::Dir => {}
            EntryKind::Link => return Err(PortError::IsLink(path.display().to_string())),
            _ => {
                return Err(PortError::Io(format!(
                    "not a directory: {}",
                    path.display()
                )));
            }
        }

        let pattern = to_extended_wide_pattern(path)?;
        let mut find_data = MaybeUninit::<WIN32_FIND_DATAW>::uninit();

        // SAFETY: `pattern` is NUL-terminated UTF-16; `find_data` is a valid output buffer.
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
            if err == ERROR_FILE_NOT_FOUND {
                return Ok(Vec::new());
            }
            return Err(win32_error_to_port(path, err));
        }
        let find_handle = OwnedFindHandle(raw_find);
        // SAFETY: `FindFirstFileExW` succeeded and initialized `find_data`.
        let mut data = unsafe { find_data.assume_init() };

        let mut entries = Vec::new();
        loop {
            let name_len = data
                .cFileName
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(data.cFileName.len());
            let name_slice = &data.cFileName[..name_len];

            if !is_dot_or_dotdot(name_slice) {
                let child_path = path.join(OsString::from_wide(name_slice));
                match self.symlink_metadata(&child_path) {
                    Ok(child_meta) => entries.push(DirEntry {
                        path: child_path,
                        meta: child_meta,
                    }),
                    Err(PortError::NotFound(_)) => {
                        // Entry vanished between enumeration and metadata query.
                    }
                    Err(err) => return Err(err),
                }
            }

            // SAFETY: `find_handle.0` is a valid search handle and `data` is a valid output struct.
            let has_next = unsafe { FindNextFileW(find_handle.0, &mut data) };
            if has_next == 0 {
                // SAFETY: `GetLastError` reads the calling thread's last-error code.
                let err = unsafe { GetLastError() };
                if err == ERROR_NO_MORE_FILES {
                    break;
                }
                return Err(win32_error_to_port(path, err));
            }
        }

        Ok(entries)
    }

    fn read_head(&self, path: &Path, max: usize) -> PortResult<Vec<u8>> {
        use std::io::Read;

        // A directory link (junction) cannot be opened as a file at all, so
        // name it as a link first.
        if self.symlink_metadata(path)?.kind == EntryKind::Link {
            return Err(PortError::IsLink(path.display().to_string()));
        }
        // `FILE_FLAG_OPEN_REPARSE_POINT` opens a link itself, never its
        // target; the checks below then refuse one that appeared since.
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|e| std_err(path, e))?;
        let meta = file.metadata().map_err(|e| std_err(path, e))?;
        if is_reparse_point(&meta) {
            return Err(PortError::IsLink(path.display().to_string()));
        }
        if !meta.is_file() {
            return Err(PortError::Io(format!("not a file: {}", path.display())));
        }
        let mut out = Vec::with_capacity(max.min(64 * 1024));
        file.take(max as u64)
            .read_to_end(&mut out)
            .map_err(|e| std_err(path, e))?;
        Ok(out)
    }

    fn read_link(&self, path: &Path) -> PortResult<PathBuf> {
        if self.symlink_metadata(path)?.kind != EntryKind::Link {
            return Err(PortError::Io(format!("not a link: {}", path.display())));
        }
        // Reads the stored target of a symlink or junction; nothing is
        // followed.
        fs::read_link(path).map_err(|e| std_err(path, e))
    }

    fn volume_free_bytes(&self, path: &Path) -> PortResult<u64> {
        let meta = self.symlink_metadata(path)?;
        // Never follow a link when querying volume free space; query its parent instead.
        let query_dir = if meta.kind == EntryKind::Dir {
            path
        } else {
            path.parent().unwrap_or(path)
        };

        let wide = to_extended_wide(query_dir)?;
        let mut free_bytes_available: u64 = 0;
        // SAFETY: `wide` is NUL-terminated UTF-16 and `free_bytes_available` is a valid u64 output.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_bytes_available,
                null_mut(),
                null_mut(),
            )
        };
        if ok == 0 {
            return Err(last_error(query_dir));
        }
        Ok(free_bytes_available)
    }

    fn volume_total_bytes(&self, path: &Path) -> PortResult<u64> {
        crate::windows::doctor::volume_space(path).map(|space| space.total_bytes)
    }

    fn volume_mount_point(&self, path: &Path) -> PortResult<std::path::PathBuf> {
        // Never follow a link: ask about its parent instead.
        let query = if self.symlink_metadata(path)?.kind == EntryKind::Link {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        crate::windows::trash::volume_root_for(query)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-winfs-{label}-{}-{n}",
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

    fn create_junction(link: &Path, target: &Path) {
        let status = Command::new("cmd")
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &target.to_string_lossy(),
            ])
            .status()
            .expect("run mklink /J");
        assert!(status.success(), "mklink /J failed");
    }

    #[test]
    fn read_head_reads_the_start_and_read_link_never_follows() {
        let dir = TempDir::new("read-head");
        let file = dir.path.join("a.jsonl");
        fs::write(&file, b"{\"cwd\":\"C:\\\\x\"}\nmore").unwrap();
        assert_eq!(NativeFileSystem.read_head(&file, 4).unwrap(), b"{\"cw");
        assert_eq!(
            NativeFileSystem.read_head(&file, 1 << 20).unwrap(),
            fs::read(&file).unwrap()
        );
        assert!(NativeFileSystem.read_head(&dir.path, 10).is_err());
        assert!(matches!(
            NativeFileSystem.read_head(&dir.path.join("missing"), 10),
            Err(PortError::NotFound(_))
        ));

        let target = dir.path.join("versions");
        fs::create_dir_all(&target).unwrap();
        let link = dir.path.join("launcher");
        create_junction(&link, &target);
        assert!(matches!(
            NativeFileSystem.read_head(&link, 10),
            Err(PortError::IsLink(_))
        ));
        let read = NativeFileSystem.read_link(&link).unwrap();
        let text = read.to_string_lossy().to_lowercase();
        assert!(
            text.ends_with(&target.to_string_lossy().to_lowercase()),
            "{text}"
        );
        assert!(NativeFileSystem.read_link(&file).is_err());
    }

    #[test]
    fn volume_mount_point_is_the_drive_root() {
        let dir = TempDir::new("mount-point");
        let mount = NativeFileSystem.volume_mount_point(&dir.path).unwrap();
        let text = mount.to_string_lossy().into_owned();
        assert!(text.ends_with('\\'), "{text}");
        let lower = |s: &str| s.to_lowercase();
        assert!(
            lower(&dir.path.to_string_lossy()).starts_with(&lower(&text)),
            "{text} is not a prefix of {}",
            dir.path.display()
        );
    }

    #[test]
    fn junction_pointing_outside_scan_root_is_not_followed() {
        let outside = TempDir::new("junction-outside");
        let secret = outside.path.join("secret.txt");
        fs::write(&secret, b"do not traverse").unwrap();

        let root = TempDir::new("junction-root");
        let inside_file = root.path.join("inside.txt");
        fs::write(&inside_file, b"ok").unwrap();
        let junction = root.path.join("escape-junction");
        create_junction(&junction, &outside.path);

        let fs_adapter = NativeFileSystem;

        // `symlink_metadata` reports the junction itself as a Link.
        let j_meta = fs_adapter.symlink_metadata(&junction).unwrap();
        assert_eq!(j_meta.kind, EntryKind::Link);

        // `read_dir` on the junction must refuse with `PortError::IsLink`.
        assert!(matches!(
            fs_adapter.read_dir(&junction),
            Err(PortError::IsLink(_))
        ));

        // Walking from `root` visits `inside.txt` and sees `escape-junction` as `Link`,
        // never descending into `outside` or seeing `secret.txt`.
        let mut stack = vec![root.path.clone()];
        let mut seen = Vec::new();
        while let Some(dir) = stack.pop() {
            for entry in fs_adapter.read_dir(&dir).unwrap() {
                seen.push((entry.path.clone(), entry.meta.kind));
                if entry.meta.kind == EntryKind::Dir {
                    stack.push(entry.path);
                }
            }
        }

        assert!(
            seen.iter()
                .any(|(p, k)| p == &inside_file && *k == EntryKind::File)
        );
        assert!(
            seen.iter()
                .any(|(p, k)| p == &junction && *k == EntryKind::Link)
        );
        assert!(
            !seen
                .iter()
                .any(|(p, _)| p.file_name() == Some(std::ffi::OsStr::new("secret.txt"))),
            "junction target was traversed: {seen:?}"
        );

        // Remove the junction cleanly before TempDir drop.
        fs::remove_dir(&junction).unwrap();
    }

    #[test]
    fn hardlink_pair_shares_identity_and_reports_allocated_size() {
        let dir = TempDir::new("hardlink");
        let a = dir.path.join("a.bin");
        let b = dir.path.join("b.bin");

        // Write 8 KiB so NTFS allocates disk clusters rather than storing resident in the MFT.
        let payload = vec![0xABu8; 8192];
        fs::write(&a, &payload).unwrap();
        fs::hard_link(&a, &b).unwrap();

        let fs_adapter = NativeFileSystem;
        let meta_a = fs_adapter.symlink_metadata(&a).unwrap();
        let meta_b = fs_adapter.symlink_metadata(&b).unwrap();

        assert_eq!(meta_a.kind, EntryKind::File);
        assert_eq!(meta_b.kind, EntryKind::File);
        assert_eq!(meta_a.identity.device, meta_b.identity.device);
        assert_eq!(meta_a.identity.inode, meta_b.identity.inode);
        assert_ne!(meta_a.identity.device, 0);
        assert_ne!(meta_a.identity.inode, 0);
        assert_eq!(meta_a.identity.nlink, 2);
        assert_eq!(meta_b.identity.nlink, 2);
        assert_eq!(meta_a.identity.size, 8192);
        assert!(
            meta_a.allocated >= 8192,
            "expected allocated >= 8192, got {}",
            meta_a.allocated
        );
        assert!(meta_a.identity.mtime.unix_ms() > 1_700_000_000_000);
    }

    #[test]
    fn long_paths_over_260_chars_work() {
        let base = TempDir::new("longpath");
        let mut deep = base.path.clone();
        let segment = "a".repeat(50);
        while deep.as_os_str().len() < 280 {
            deep.push(&segment);
        }
        let extended_deep = PathBuf::from(format!(r"\\?\{}", deep.display()));
        fs::create_dir_all(&extended_deep).unwrap();
        let file = deep.join("payload.txt");
        let extended_file = extended_deep.join("payload.txt");
        fs::write(&extended_file, b"long path payload").unwrap();

        assert!(file.as_os_str().len() > 260);

        let fs_adapter = NativeFileSystem;
        let meta = fs_adapter.symlink_metadata(&file).unwrap();
        assert_eq!(meta.kind, EntryKind::File);
        assert_eq!(meta.identity.size, 17);

        let entries = fs_adapter.read_dir(&deep).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].path, file);

        assert!(fs_adapter.volume_free_bytes(&file).unwrap() > 0);

        // Clean up using extended path so standard remove_dir_all doesn't fail on MAX_PATH.
        let _ = fs::remove_dir_all(&extended_deep);
    }

    #[test]
    fn missing_path_returns_not_found() {
        let dir = TempDir::new("missing");
        let absent = dir.path.join("does-not-exist");
        let fs_adapter = NativeFileSystem;
        assert!(matches!(
            fs_adapter.symlink_metadata(&absent),
            Err(PortError::NotFound(_))
        ));
        assert!(matches!(
            fs_adapter.read_dir(&absent),
            Err(PortError::NotFound(_))
        ));
    }
}
