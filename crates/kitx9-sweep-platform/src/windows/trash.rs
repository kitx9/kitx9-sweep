use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::mem::MaybeUninit;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::FromRawHandle;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};

use kitx9_sweep_core::{FileIdentity, Timestamp, TrashTicket};
use kitx9_sweep_engine::ports::{FileSystem, PortError, PortResult, Trash};
use windows::Win32::Foundation::{RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FILEOPERATION_FLAGS, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    FOF_WANTNUKEWARNING, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation, IFileOperation,
    IShellItem, SHCreateItemFromParsingName,
};
use windows::core::PCWSTR;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, ERROR_BAD_NETPATH, ERROR_FILE_EXISTS,
    ERROR_FILE_NOT_FOUND, ERROR_INVALID_NAME, ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND,
    ERROR_PRIVILEGE_NOT_HELD, FILETIME, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree,
};
use windows_sys::Win32::Security::Authorization::ConvertSidToStringSidW;
use windows_sys::Win32::Security::{GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CreateFileW, DeleteFileW, FILE_ATTRIBUTE_DIRECTORY,
    FILE_ATTRIBUTE_NORMAL, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
    FILE_GENERIC_WRITE, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FIND_FIRST_EX_LARGE_FETCH, FindClose, FindExInfoBasic, FindExSearchNameMatch, FindFirstFileExW,
    FindNextFileW, GetFileAttributesW, GetFileInformationByHandle, GetVolumePathNameW,
    INVALID_FILE_ATTRIBUTES, MoveFileExW, OPEN_EXISTING, RemoveDirectoryW, SetFileAttributesW,
    WIN32_FIND_DATAW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use super::fs::to_extended_wide;

/// Classic Win32 MAX_PATH limit (including NUL terminator).
const MAX_PATH_UTF16: usize = 260;

/// Safety margin (2 seconds in 100ns FILETIME ticks) when matching `$I` deletion timestamps.
const FILETIME_MATCH_SLACK_TICKS: u64 = 20_000_000;

/// Recycle Bin `$I` metadata format versions.
const RECYCLE_BIN_I_VERSION_VISTA: u64 = 1;
const RECYCLE_BIN_I_VERSION_WIN10: u64 = 2;

static FALLBACK_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Recycle Bin via `IFileOperation` with `FOFX_RECYCLEONDELETE`.
///
/// Records the actual `$Recycle.Bin\<SID>\$R...` landing path in
/// [`TrashTicket::trash_path`] by reading the `$I` metadata files after the
/// move. Never follows symlinks, junctions, or other reparse points.
///
/// With a root (tests only, see
/// [`TEST_TRASH_DIR_ENV`](crate::common::env::TEST_TRASH_DIR_ENV)), items are
/// moved into that directory instead and the Recycle Bin is never used.
#[derive(Debug, Clone, Default)]
pub struct NativeTrash {
    root: Option<PathBuf>,
}

impl NativeTrash {
    /// A plain directory standing in for the Recycle Bin, for tests.
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    /// The Recycle Bin (the default), or the test trash directory when
    /// `KITX9_SWEEP_TEST_TRASH_DIR` is set.
    pub fn from_env() -> Self {
        crate::common::env::test_trash_dir().map_or_else(Self::default, Self::with_root)
    }
}

/// Collision suffix attempts in a test trash directory before giving up.
const MAX_NAME_ATTEMPTS: u32 = 10_000;

/// Identity of the object at `path`, read the same way the file system port
/// reads it, or `None` when it cannot be read.
fn identity_at(path: &Path) -> Option<FileIdentity> {
    super::fs::NativeFileSystem
        .symlink_metadata(path)
        .ok()
        .map(|m| m.identity)
}

/// Moves `original_path` into the test trash directory `root` under a free
/// name (`<name>`, then `<name>.2`, ...). Never follows reparse points and
/// never replaces an existing entry.
fn move_into_dir(original_path: &Path, root: &Path) -> PortResult<PathBuf> {
    match lstat_attributes(root)? {
        Some(attrs) if (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0 => {
            return Err(PortError::IsLink(root.display().to_string()));
        }
        Some(attrs) if (attrs & FILE_ATTRIBUTE_DIRECTORY) == 0 => {
            return Err(PortError::Io(format!(
                "test trash is not a directory: {}",
                root.display()
            )));
        }
        Some(_) => {}
        None => std::fs::create_dir_all(root)
            .map_err(|e| PortError::Io(format!("{}: {e}", root.display())))?,
    }
    let base = original_path.file_name().ok_or_else(|| {
        PortError::Io(format!(
            "cannot trash path without file name: {}",
            original_path.display()
        ))
    })?;
    let src_wide = to_extended_wide(original_path)?;
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let mut name = base.to_os_string();
        if attempt > 1 {
            name.push(format!(".{attempt}"));
        }
        let dest = root.join(name);
        let dest_wide = to_extended_wide(&dest)?;
        // Flags = 0: fail instead of replacing an existing destination.
        // SAFETY: both are NUL-terminated UTF-16 extended-length paths.
        let ok = unsafe { MoveFileExW(src_wide.as_ptr(), dest_wide.as_ptr(), 0) };
        if ok != 0 {
            return Ok(dest);
        }
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let code = unsafe { GetLastError() };
        if code == ERROR_ALREADY_EXISTS || code == ERROR_FILE_EXISTS {
            continue;
        }
        return Err(win32_error_to_port(original_path, code));
    }
    Err(PortError::Io(format!(
        "exhausted unique trash names for {}",
        original_path.display()
    )))
}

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

struct ComGuard {
    should_uninit: bool,
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            // SAFETY: Matches a successful `CoInitializeEx` call on the current thread.
            unsafe {
                CoUninitialize();
            }
        }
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

fn current_filetime_ticks() -> u64 {
    let mut ft = MaybeUninit::<FILETIME>::uninit();
    // SAFETY: `ft` is a valid writable `FILETIME` buffer.
    unsafe {
        GetSystemTimeAsFileTime(ft.as_mut_ptr());
    }
    // SAFETY: `GetSystemTimeAsFileTime` initialized `ft`.
    let ft = unsafe { ft.assume_init() };
    ((u64::from(ft.dwHighDateTime)) << 32) | u64::from(ft.dwLowDateTime)
}

/// Converts a NUL-terminated extended-length UTF-16 path (`\\?\C:\...` or
/// `\\?\UNC\server\share\...`) into a standard full `PathBuf` without the
/// `\\?\` prefix.
fn extended_wide_to_display_path(extended: &[u16]) -> PathBuf {
    let len = extended
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(extended.len());
    let slice = &extended[..len];

    const EXTENDED_UNC: [u16; 8] = [
        b'\\' as u16,
        b'\\' as u16,
        b'?' as u16,
        b'\\' as u16,
        b'U' as u16,
        b'N' as u16,
        b'C' as u16,
        b'\\' as u16,
    ];
    const EXTENDED_PREFIX: [u16; 4] = [b'\\' as u16, b'\\' as u16, b'?' as u16, b'\\' as u16];

    if slice.len() >= EXTENDED_UNC.len() && slice[..EXTENDED_UNC.len()] == EXTENDED_UNC {
        let mut unc = Vec::with_capacity(2 + slice.len() - EXTENDED_UNC.len());
        unc.push(b'\\' as u16);
        unc.push(b'\\' as u16);
        unc.extend_from_slice(&slice[EXTENDED_UNC.len()..]);
        PathBuf::from(OsString::from_wide(&unc))
    } else if slice.len() >= EXTENDED_PREFIX.len()
        && slice[..EXTENDED_PREFIX.len()] == EXTENDED_PREFIX
    {
        PathBuf::from(OsString::from_wide(&slice[EXTENDED_PREFIX.len()..]))
    } else {
        PathBuf::from(OsString::from_wide(slice))
    }
}

/// Normalizes a Windows path string for case-insensitive comparison against
/// `$I` metadata entries.
fn normalize_for_match(path: &str) -> String {
    let stripped = if let Some(rest) = path.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = path.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        path.to_owned()
    };
    let trimmed = if stripped.len() > 3 {
        stripped.trim_end_matches('\\')
    } else {
        stripped.as_str()
    };
    trimmed.to_lowercase()
}

/// Queries Win32 file attributes without following reparse points.
/// Returns `Ok(Some(attrs))` if the entry exists, `Ok(None)` if not found.
fn lstat_attributes(path: &Path) -> PortResult<Option<u32>> {
    let wide = to_extended_wide(path)?;
    // SAFETY: `wide` is NUL-terminated UTF-16; `FILE_FLAG_OPEN_REPARSE_POINT`
    // ensures symlinks, junctions, and other reparse points are not followed.
    let raw = unsafe {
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
    if raw == INVALID_HANDLE_VALUE {
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let code = unsafe { GetLastError() };
        if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(None);
        }
        return Err(win32_error_to_port(path, code));
    }
    let handle = OwnedHandle(raw);

    let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    // SAFETY: `handle.0` is an open file handle and `info` is a valid output buffer.
    let ok = unsafe { GetFileInformationByHandle(handle.0, info.as_mut_ptr()) };
    if ok == 0 {
        return Err(last_error(path));
    }
    // SAFETY: `GetFileInformationByHandle` succeeded and initialized `info`.
    let info = unsafe { info.assume_init() };
    Ok(Some(info.dwFileAttributes))
}

/// Queries the current user's SID string (e.g. `S-1-5-21-...`).
fn current_user_sid() -> PortResult<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `GetCurrentProcess` returns a pseudo-handle; `token` is a valid output pointer.
    let ok = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if ok == 0 {
        return Err(last_error(Path::new("$Recycle.Bin")));
    }
    let token = OwnedHandle(token);

    let mut needed: u32 = 0;
    // SAFETY: Passing null buffer queries the required buffer size for `TokenUser`.
    unsafe {
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut needed);
    }
    if needed == 0 {
        return Err(last_error(Path::new("$Recycle.Bin")));
    }

    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` has length `needed` bytes as requested by `GetTokenInformation`.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast(),
            needed,
            &mut needed,
        )
    };
    if ok == 0 {
        return Err(last_error(Path::new("$Recycle.Bin")));
    }

    // SAFETY: `GetTokenInformation(TokenUser)` writes a `TOKEN_USER` struct at the start of `buf`.
    let token_user = unsafe { &*(buf.as_ptr().cast::<TOKEN_USER>()) };
    let mut sid_str_ptr: *mut u16 = null_mut();
    // SAFETY: `token_user.User.Sid` is a valid SID pointer owned by `buf`.
    let ok = unsafe { ConvertSidToStringSidW(token_user.User.Sid, &mut sid_str_ptr) };
    if ok == 0 || sid_str_ptr.is_null() {
        return Err(last_error(Path::new("$Recycle.Bin")));
    }

    struct LocalAllocGuard(*mut u16);
    impl Drop for LocalAllocGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was allocated by `ConvertSidToStringSidW` and must be freed with `LocalFree`.
                unsafe {
                    LocalFree(self.0.cast());
                }
            }
        }
    }
    let _guard = LocalAllocGuard(sid_str_ptr);

    let mut len = 0usize;
    // SAFETY: `sid_str_ptr` is a valid NUL-terminated UTF-16 string allocated by Windows.
    unsafe {
        while *sid_str_ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(sid_str_ptr, len);
        Ok(String::from_utf16_lossy(slice))
    }
}

/// Returns the volume mount root for `path` (e.g. `C:\`).
pub(crate) fn volume_root_for(path: &Path) -> PortResult<PathBuf> {
    let extended = to_extended_wide(path)?;
    let display_path = extended_wide_to_display_path(&extended);
    let mut query: Vec<u16> = display_path.as_os_str().encode_wide().collect();
    query.push(0);

    let mut buf = vec![0u16; query.len().max(MAX_PATH_UTF16) + 16];
    // SAFETY: `query` is NUL-terminated UTF-16; `buf` has length `buf.len()`.
    let ok = unsafe { GetVolumePathNameW(query.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    if ok == 0 {
        // Fallback: extract drive root `X:\` directly if `GetVolumePathNameW` fails on very long paths.
        let s = display_path.to_string_lossy();
        let bytes = s.as_bytes();
        if bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\' {
            return Ok(PathBuf::from(&s[..3]));
        }
        return Err(last_error(path));
    }

    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(PathBuf::from(OsString::from_wide(&buf[..len])))
}

/// Returns `<VolumeRoot>\$Recycle.Bin\<SID>` for the volume containing `path`.
fn recycle_bin_dir_for(path: &Path) -> PortResult<PathBuf> {
    let root = volume_root_for(path)?;
    let sid = current_user_sid()?;
    Ok(root.join("$Recycle.Bin").join(sid))
}

/// Parsed contents of a Recycle Bin `$I...` metadata file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct RecycleBinInfo {
    original_size: u64,
    deletion_time_ticks: u64,
    original_path: String,
}

/// Parses a Windows Recycle Bin `$I` metadata file (Vista/7/8 v1 or Windows 10/11 v2).
fn parse_i_file(bytes: &[u8]) -> Option<RecycleBinInfo> {
    if bytes.len() < 24 {
        return None;
    }
    let version = u64::from_le_bytes(bytes[0..8].try_into().ok()?);
    let original_size = u64::from_le_bytes(bytes[8..16].try_into().ok()?);
    let deletion_time_ticks = u64::from_le_bytes(bytes[16..24].try_into().ok()?);

    let utf16_bytes = match version {
        RECYCLE_BIN_I_VERSION_VISTA => {
            // Fixed 260 UTF-16 code units (520 bytes) starting at offset 24.
            let end = bytes.len().min(24 + 520);
            &bytes[24..end]
        }
        RECYCLE_BIN_I_VERSION_WIN10 => {
            if bytes.len() < 28 {
                return None;
            }
            let char_count = u32::from_le_bytes(bytes[24..28].try_into().ok()?) as usize;
            let byte_len = char_count.checked_mul(2)?;
            let end = 28usize.checked_add(byte_len)?;
            if bytes.len() < end {
                return None;
            }
            &bytes[28..end]
        }
        _ => return None,
    };

    let mut units = Vec::with_capacity(utf16_bytes.len() / 2);
    for chunk in utf16_bytes.as_chunks::<2>().0 {
        let code_unit = u16::from_le_bytes(*chunk);
        if code_unit == 0 {
            break;
        }
        units.push(code_unit);
    }

    let original_path = String::from_utf16_lossy(&units);
    if original_path.is_empty() {
        return None;
    }
    Some(RecycleBinInfo {
        original_size,
        deletion_time_ticks,
        original_path,
    })
}

/// Encodes a Windows 10/11 v2 `$I` metadata file.
fn encode_i_file_v2(original_size: u64, deletion_time_ticks: u64, original_path: &Path) -> Vec<u8> {
    let mut path_units: Vec<u16> = original_path.as_os_str().encode_wide().collect();
    path_units.push(0);
    let char_count = path_units.len() as u32;

    let mut out = Vec::with_capacity(28 + path_units.len() * 2);
    out.extend_from_slice(&RECYCLE_BIN_I_VERSION_WIN10.to_le_bytes());
    out.extend_from_slice(&original_size.to_le_bytes());
    out.extend_from_slice(&deletion_time_ticks.to_le_bytes());
    out.extend_from_slice(&char_count.to_le_bytes());
    for unit in path_units {
        out.extend_from_slice(&unit.to_le_bytes());
    }
    out
}

/// Reads all bytes of a file via `CreateFileW` with extended-length path and
/// `FILE_FLAG_OPEN_REPARSE_POINT` (never follows links).
fn read_file_no_follow(path: &Path) -> PortResult<Vec<u8>> {
    let wide = to_extended_wide(path)?;
    // SAFETY: `wide` is NUL-terminated UTF-16; `FILE_FLAG_OPEN_REPARSE_POINT`
    // avoids following links.
    let raw = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT,
            null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(last_error(path));
    }
    // SAFETY: `raw` is a valid owned file handle.
    let mut file = unsafe { File::from_raw_handle(raw.cast()) };
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)
        .map_err(|e| PortError::Io(format!("{}: {e}", path.display())))?;
    Ok(buf)
}

/// Lists all `$I*` filenames currently in `bin_dir`.
fn list_i_file_names(bin_dir: &Path) -> PortResult<Vec<String>> {
    let mut pattern = to_extended_wide(bin_dir)?;
    pattern.pop(); // remove NUL
    if pattern.last().copied() != Some(b'\\' as u16) {
        pattern.push(b'\\' as u16);
    }
    pattern.extend_from_slice(&[b'$' as u16, b'I' as u16, b'*' as u16, 0]);

    let mut find_data = MaybeUninit::<WIN32_FIND_DATAW>::uninit();
    // SAFETY: `pattern` is NUL-terminated UTF-16; `find_data` is a valid output struct.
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
        let code = unsafe { GetLastError() };
        if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(Vec::new());
        }
        return Err(win32_error_to_port(bin_dir, code));
    }
    let find_handle = OwnedFindHandle(raw_find);
    // SAFETY: `FindFirstFileExW` succeeded and initialized `find_data`.
    let mut data = unsafe { find_data.assume_init() };

    let mut names = Vec::new();
    loop {
        let len = data
            .cFileName
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(data.cFileName.len());
        let name = String::from_utf16_lossy(&data.cFileName[..len]);
        if name.starts_with("$I") {
            names.push(name);
        }

        // SAFETY: `find_handle.0` is a valid search handle and `data` is a valid output struct.
        let has_next = unsafe { FindNextFileW(find_handle.0, &mut data) };
        if has_next == 0 {
            // SAFETY: `GetLastError` reads the calling thread's last-error code.
            let code = unsafe { GetLastError() };
            if code == ERROR_NO_MORE_FILES {
                break;
            }
            return Err(win32_error_to_port(bin_dir, code));
        }
    }

    Ok(names)
}

/// Finds the `$R...` entry in `bin_dir` corresponding to a just-trashed item by
/// inspecting `$I...` metadata files (original path + deletion time).
fn find_trashed_r_path(
    bin_dir: &Path,
    original_path: &Path,
    before_ticks: u64,
    preexisting_i_names: &HashSet<String>,
) -> PortResult<PathBuf> {
    let target_norm = normalize_for_match(&original_path.to_string_lossy());
    let min_ticks = before_ticks.saturating_sub(FILETIME_MATCH_SLACK_TICKS);

    let names = list_i_file_names(bin_dir)?;
    // (is_new, deletion_time_ticks, r_path)
    let mut best: Option<(bool, u64, PathBuf)> = None;

    for i_name in names {
        let Some(suffix) = i_name.strip_prefix("$I") else {
            continue;
        };
        let i_path = bin_dir.join(&i_name);
        let Ok(bytes) = read_file_no_follow(&i_path) else {
            continue;
        };
        let Some(info) = parse_i_file(&bytes) else {
            continue;
        };
        if info.deletion_time_ticks < min_ticks {
            continue;
        }
        if normalize_for_match(&info.original_path) != target_norm {
            continue;
        }

        let r_path = bin_dir.join(format!("$R{suffix}"));
        if !matches!(lstat_attributes(&r_path), Ok(Some(_))) {
            continue;
        }

        let is_new = !preexisting_i_names.contains(&i_name);
        let replace = match &best {
            None => true,
            Some((best_new, best_ticks, _)) => {
                (is_new, info.deletion_time_ticks) > (*best_new, *best_ticks)
            }
        };
        if replace {
            best = Some((is_new, info.deletion_time_ticks, r_path));
        }
    }

    best.map(|(_, _, r_path)| r_path).ok_or_else(|| {
        PortError::Io(format!(
            "item moved to Recycle Bin but matching $I/$R entry was not found in {} for {}",
            bin_dir.display(),
            original_path.display()
        ))
    })
}

/// Runs `IFileOperation::DeleteItem` with `FOFX_RECYCLEONDELETE` on an STA thread.
fn recycle_via_ifileoperation_sta(path: &Path) -> Result<(), String> {
    // SAFETY: Initializes COM in STA mode for the current thread.
    let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    let _guard = if hr == S_OK || hr == S_FALSE {
        ComGuard {
            should_uninit: true,
        }
    } else if hr == RPC_E_CHANGED_MODE {
        // Current thread is MTA; run `IFileOperation` on a dedicated STA thread.
        let owned = path.to_path_buf();
        return std::thread::spawn(move || recycle_via_ifileoperation_sta(&owned))
            .join()
            .map_err(|_| "STA worker thread panicked".to_owned())?;
    } else {
        return Err(format!("CoInitializeEx failed: {hr:?}"));
    };

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    // SAFETY: COM is initialized on this thread; `wide` is NUL-terminated UTF-16.
    unsafe {
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)
            .map_err(|e| format!("CoCreateInstance(FileOperation) failed: {e}"))?;

        let flags: FILEOPERATION_FLAGS = FOF_ALLOWUNDO
            | FOF_SILENT
            | FOF_NOCONFIRMATION
            | FOF_NOERRORUI
            | FOF_WANTNUKEWARNING
            | FOFX_RECYCLEONDELETE
            | FOFX_EARLYFAILURE;
        op.SetOperationFlags(flags)
            .map_err(|e| format!("SetOperationFlags failed: {e}"))?;

        let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
            .map_err(|e| format!("SHCreateItemFromParsingName failed: {e}"))?;

        op.DeleteItem(&item, None)
            .map_err(|e| format!("DeleteItem failed: {e}"))?;

        op.PerformOperations()
            .map_err(|e| format!("PerformOperations failed: {e}"))?;

        let aborted = op
            .GetAnyOperationsAborted()
            .map_err(|e| format!("GetAnyOperationsAborted failed: {e}"))?;
        if aborted.as_bool() {
            return Err("Recycle Bin operation was aborted".to_owned());
        }
    }

    Ok(())
}

/// Fallback for extended-length paths (`>= MAX_PATH`) when Shell's
/// `SHCreateItemFromParsingName` / `IFileOperation` rejects the path length:
/// moves the item directly into `$Recycle.Bin\<SID>\$R...` using `\\?\`
/// Win32 APIs and writes a standard Windows 10/11 v2 `$I...` metadata file.
fn recycle_long_path_direct(
    original_path: &Path,
    bin_dir: &Path,
    bytes_reclaimable: u64,
) -> PortResult<PathBuf> {
    const ALPHABET: &[u8; 36] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let ext = original_path
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 16)
        .map(|e| format!(".{e}"))
        .unwrap_or_default();

    let src_wide = to_extended_wide(original_path)?;
    let ticks = current_filetime_ticks();
    let i_bytes = encode_i_file_v2(bytes_reclaimable, ticks, original_path);

    let pid = u64::from(std::process::id());
    for attempt in 0..64u64 {
        let seq = FALLBACK_COUNTER.fetch_add(1, Ordering::Relaxed);
        let mut seed = ticks
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(pid << 16)
            .wrapping_add(seq.wrapping_mul(1_442_695_040_888_963_407))
            .wrapping_add(attempt);

        let mut id = String::with_capacity(6);
        for _ in 0..6 {
            let idx = (seed % 36) as usize;
            seed /= 36;
            id.push(ALPHABET[idx] as char);
        }

        let i_path = bin_dir.join(format!("$I{id}{ext}"));
        let r_path = bin_dir.join(format!("$R{id}{ext}"));
        let i_wide = to_extended_wide(&i_path)?;
        let r_wide = to_extended_wide(&r_path)?;

        // Atomically reserve the `$I` filename with `CREATE_NEW`.
        // SAFETY: `i_wide` is NUL-terminated UTF-16; all other parameters are valid.
        let raw_i = unsafe {
            CreateFileW(
                i_wide.as_ptr(),
                FILE_GENERIC_WRITE,
                0,
                null(),
                CREATE_NEW,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if raw_i == INVALID_HANDLE_VALUE {
            // SAFETY: `GetLastError` reads the calling thread's last-error code.
            let code = unsafe { GetLastError() };
            if code == ERROR_FILE_EXISTS || code == ERROR_ALREADY_EXISTS {
                continue;
            }
            return Err(win32_error_to_port(&i_path, code));
        }

        let write_result = {
            // SAFETY: `raw_i` is a valid owned file handle created by `CreateFileW`.
            let mut file = unsafe { File::from_raw_handle(raw_i.cast()) };
            file.write_all(&i_bytes)
                .map_err(|e| PortError::Io(format!("{}: {e}", i_path.display())))
        };

        if let Err(err) = write_result {
            let _ = delete_file_force(&i_path);
            return Err(err);
        }

        // Move the source entry to `$R...` without replacing any existing entry.
        // SAFETY: `src_wide` and `r_wide` are NUL-terminated UTF-16 extended-length paths.
        let moved = unsafe { MoveFileExW(src_wide.as_ptr(), r_wide.as_ptr(), 0) };
        if moved == 0 {
            let err = last_error(original_path);
            let _ = delete_file_force(&i_path);
            return Err(err);
        }

        return Ok(r_path);
    }

    Err(PortError::Io(format!(
        "failed to allocate unique Recycle Bin entry in {} for {}",
        bin_dir.display(),
        original_path.display()
    )))
}

/// Derives the sibling `$I...` metadata path from a `$R...` path.
fn sibling_i_path(r_path: &Path) -> Option<PathBuf> {
    let name = r_path.file_name()?.to_str()?;
    let suffix = name.strip_prefix("$R")?;
    Some(r_path.parent()?.join(format!("$I{suffix}")))
}

/// Clears `FILE_ATTRIBUTE_READONLY` if present so Win32 deletion succeeds on
/// read-only files/directories.
fn clear_readonly_if_needed(wide: &[u16], attrs: u32) {
    if (attrs & FILE_ATTRIBUTE_READONLY) != 0 {
        // SAFETY: `wide` is NUL-terminated UTF-16.
        unsafe {
            SetFileAttributesW(wide.as_ptr(), attrs & !FILE_ATTRIBUTE_READONLY);
        }
    }
}

/// Deletes a single file (never following reparse points), ignoring `NotFound`.
fn delete_file_force(path: &Path) -> PortResult<()> {
    let wide = to_extended_wide(path)?;
    // SAFETY: `wide` is NUL-terminated UTF-16.
    let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
    if attrs == INVALID_FILE_ATTRIBUTES {
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let code = unsafe { GetLastError() };
        if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(());
        }
        return Err(win32_error_to_port(path, code));
    }
    clear_readonly_if_needed(&wide, attrs);

    // SAFETY: `wide` is NUL-terminated UTF-16.
    let ok = unsafe { DeleteFileW(wide.as_ptr()) };
    if ok == 0 {
        // SAFETY: `GetLastError` reads the calling thread's last-error code.
        let code = unsafe { GetLastError() };
        if matches!(code, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
            return Ok(());
        }
        return Err(win32_error_to_port(path, code));
    }
    Ok(())
}

/// Recursively deletes `path` without ever following symlinks, junctions, or
/// other reparse points, returning the total logical bytes of regular files deleted.
fn purge_tree_no_follow(path: &Path) -> PortResult<u64> {
    let wide = to_extended_wide(path)?;
    // SAFETY: `wide` is NUL-terminated UTF-16; `FILE_FLAG_OPEN_REPARSE_POINT`
    // guarantees we inspect the entry itself, never a link target.
    let raw = unsafe {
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
    if raw == INVALID_HANDLE_VALUE {
        return Err(last_error(path));
    }

    let (attrs, file_size) = {
        let handle = OwnedHandle(raw);
        let mut info = MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
        // SAFETY: `handle.0` is a valid open handle and `info` is a valid output struct.
        let ok = unsafe { GetFileInformationByHandle(handle.0, info.as_mut_ptr()) };
        if ok == 0 {
            return Err(last_error(path));
        }
        // SAFETY: `GetFileInformationByHandle` succeeded and initialized `info`.
        let info = unsafe { info.assume_init() };
        let size = (u64::from(info.nFileSizeHigh) << 32) | u64::from(info.nFileSizeLow);
        (info.dwFileAttributes, size)
    };

    let is_reparse = (attrs & FILE_ATTRIBUTE_REPARSE_POINT) != 0;
    let is_dir = (attrs & FILE_ATTRIBUTE_DIRECTORY) != 0;

    if is_reparse {
        clear_readonly_if_needed(&wide, attrs);
        let ok = if is_dir {
            // SAFETY: `wide` is NUL-terminated UTF-16; `RemoveDirectoryW` removes a directory
            // reparse point (junction or directory symlink) without touching its target.
            unsafe { RemoveDirectoryW(wide.as_ptr()) }
        } else {
            // SAFETY: `wide` is NUL-terminated UTF-16; `DeleteFileW` removes a file symlink
            // without touching its target.
            unsafe { DeleteFileW(wide.as_ptr()) }
        };
        if ok == 0 {
            return Err(last_error(path));
        }
        return Ok(0);
    }

    if !is_dir {
        clear_readonly_if_needed(&wide, attrs);
        // SAFETY: `wide` is NUL-terminated UTF-16.
        let ok = unsafe { DeleteFileW(wide.as_ptr()) };
        if ok == 0 {
            return Err(last_error(path));
        }
        return Ok(file_size);
    }

    // Real directory: enumerate children and purge recursively.
    let mut pattern = wide.clone();
    pattern.pop(); // remove NUL
    if pattern.last().copied() != Some(b'\\' as u16) {
        pattern.push(b'\\' as u16);
    }
    pattern.push(b'*' as u16);
    pattern.push(0);

    let mut freed: u64 = 0;
    let mut find_data = MaybeUninit::<WIN32_FIND_DATAW>::uninit();
    // SAFETY: `pattern` is NUL-terminated UTF-16; `find_data` is a valid output struct.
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
        let code = unsafe { GetLastError() };
        if code != ERROR_FILE_NOT_FOUND {
            return Err(win32_error_to_port(path, code));
        }
    } else {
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
            let is_dot = name_slice == [b'.' as u16] || name_slice == [b'.' as u16, b'.' as u16];

            if !is_dot {
                let child = path.join(OsString::from_wide(name_slice));
                match purge_tree_no_follow(&child) {
                    Ok(bytes) => freed = freed.saturating_add(bytes),
                    Err(PortError::NotFound(_)) => {}
                    Err(err) => return Err(err),
                }
            }

            // SAFETY: `find_handle.0` is a valid search handle and `data` is a valid output struct.
            let has_next = unsafe { FindNextFileW(find_handle.0, &mut data) };
            if has_next == 0 {
                // SAFETY: `GetLastError` reads the calling thread's last-error code.
                let code = unsafe { GetLastError() };
                if code == ERROR_NO_MORE_FILES {
                    break;
                }
                return Err(win32_error_to_port(path, code));
            }
        }
    }

    clear_readonly_if_needed(&wide, attrs);
    // SAFETY: `wide` is NUL-terminated UTF-16.
    let ok = unsafe { RemoveDirectoryW(wide.as_ptr()) };
    if ok == 0 {
        return Err(last_error(path));
    }

    Ok(freed)
}

/// Moves `original_path` to its volume's Recycle Bin and returns the
/// `$R...` path it landed at.
fn move_to_recycle_bin(original_path: &Path, bytes_reclaimable: u64) -> PortResult<PathBuf> {
    let bin_dir = recycle_bin_dir_for(original_path)?;

    let preexisting: HashSet<String> = list_i_file_names(&bin_dir)?.into_iter().collect();
    let before_ticks = current_filetime_ticks();

    let utf16_len = original_path.as_os_str().encode_wide().count() + 1;
    match recycle_via_ifileoperation_sta(original_path) {
        Ok(()) => find_trashed_r_path(&bin_dir, original_path, before_ticks, &preexisting),
        Err(_shell_err) if utf16_len >= MAX_PATH_UTF16 => {
            // Shell's `SHCreateItemFromParsingName` does not always support paths >= MAX_PATH;
            // fall back to moving via `\\?\` extended paths and writing a v2 `$I` record.
            recycle_long_path_direct(original_path, &bin_dir, bytes_reclaimable)
        }
        Err(shell_err) => Err(PortError::Io(format!(
            "failed to move {} to Recycle Bin: {shell_err}",
            original_path.display()
        ))),
    }
}

impl Trash for NativeTrash {
    fn move_to_trash(
        &self,
        path: &Path,
        now: Timestamp,
        bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket> {
        // Verify existence without following links.
        if lstat_attributes(path)?.is_none() {
            return Err(PortError::NotFound(path.display().to_string()));
        }

        let extended = to_extended_wide(path)?;
        let original_path = extended_wide_to_display_path(&extended);
        let trash_path = match &self.root {
            Some(root) => move_into_dir(&original_path, root)?,
            None => move_to_recycle_bin(&original_path, bytes_reclaimable)?,
        };

        let mut ticket = TrashTicket::new(
            original_path.display().to_string(),
            trash_path.display().to_string(),
            now,
            bytes_reclaimable,
        );
        ticket.identity = identity_at(&trash_path);
        Ok(ticket)
    }

    fn restore(&self, ticket: &TrashTicket) -> PortResult<()> {
        let trash_path = Path::new(&ticket.trash_path);
        let original_path = Path::new(&ticket.original_path);

        if lstat_attributes(trash_path)?.is_none() {
            return Err(PortError::NotFound(ticket.trash_path.clone()));
        }

        // Refuse if anything (including a dangling link) already occupies `original_path`.
        if lstat_attributes(original_path)?.is_some() {
            return Err(PortError::Io(format!(
                "original path already exists: {}",
                original_path.display()
            )));
        }

        let trash_wide = to_extended_wide(trash_path)?;
        let original_wide = to_extended_wide(original_path)?;

        // Flags = 0: never overwrite an existing destination (TOCTOU-safe).
        // SAFETY: `trash_wide` and `original_wide` are NUL-terminated UTF-16 extended paths.
        let ok = unsafe { MoveFileExW(trash_wide.as_ptr(), original_wide.as_ptr(), 0) };
        if ok == 0 {
            return Err(last_error(original_path));
        }

        if let Some(i_path) = sibling_i_path(trash_path) {
            delete_file_force(&i_path)?;
        }

        Ok(())
    }

    fn purge(&self, ticket: &TrashTicket) -> PortResult<u64> {
        let trash_path = Path::new(&ticket.trash_path);
        if lstat_attributes(trash_path)?.is_none() {
            return Err(PortError::NotFound(ticket.trash_path.clone()));
        }

        let freed = purge_tree_no_follow(trash_path)?;

        if let Some(i_path) = sibling_i_path(trash_path) {
            delete_file_force(&i_path)?;
        }

        Ok(freed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let n = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-wintrash-{label}-{}-{n}",
                std::process::id()
            ));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self { path: dir }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = purge_tree_no_follow(&self.path);
        }
    }

    /// Best-effort cleanup guard so a panicking test does not leave entries in the Recycle Bin.
    struct TicketCleanup(Option<TrashTicket>);

    impl TicketCleanup {
        fn new(ticket: TrashTicket) -> Self {
            Self(Some(ticket))
        }

        fn disarm(&mut self) -> TrashTicket {
            self.0.take().expect("ticket already disarmed")
        }
    }

    impl Drop for TicketCleanup {
        fn drop(&mut self) {
            if let Some(ticket) = self.0.take() {
                let _ = NativeTrash::default().purge(&ticket);
            }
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

    fn sample_now() -> Timestamp {
        Timestamp::from_unix_ms(1_765_000_000_000)
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn round_trip_file_trash_restore_and_purge() {
        let tmp = TempDir::new("file-roundtrip");
        let file = tmp.path.join("hello.txt");
        let payload = b"kitx9-sweep windows recycle bin round trip";
        fs::write(&file, payload).expect("write test file");

        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&file, sample_now(), payload.len() as u64)
            .expect("move_to_trash");
        let mut guard = TicketCleanup::new(ticket.clone());

        assert!(!file.exists(), "original file should be gone after trash");
        let r_path = PathBuf::from(&ticket.trash_path);
        let i_path = sibling_i_path(&r_path).expect("trash_path should start with $R");
        assert!(
            ticket.trash_path.to_lowercase().contains("$recycle.bin"),
            "trash_path should be inside $Recycle.Bin: {}",
            ticket.trash_path
        );
        assert!(r_path.exists(), "$R entry should exist in Recycle Bin");
        assert!(
            i_path.exists(),
            "$I metadata file should exist in Recycle Bin"
        );

        let i_bytes = read_file_no_follow(&i_path).expect("read $I");
        let parsed = parse_i_file(&i_bytes).expect("parse $I");
        assert_eq!(
            normalize_for_match(&parsed.original_path),
            normalize_for_match(&ticket.original_path)
        );

        let ticket = guard.disarm();
        trash.restore(&ticket).expect("restore");
        assert_eq!(fs::read(&file).expect("read restored"), payload);
        assert!(!r_path.exists(), "$R entry should be gone after restore");
        assert!(!i_path.exists(), "$I metadata should be gone after restore");

        // Trash again and purge permanently.
        let ticket2 = trash
            .move_to_trash(&file, sample_now(), payload.len() as u64)
            .expect("move_to_trash second time");
        let mut guard2 = TicketCleanup::new(ticket2.clone());
        let r_path2 = PathBuf::from(&ticket2.trash_path);
        let i_path2 = sibling_i_path(&r_path2).expect("sibling $I");

        let ticket2 = guard2.disarm();
        let freed = trash.purge(&ticket2).expect("purge");
        assert_eq!(freed, payload.len() as u64);
        assert!(!r_path2.exists(), "$R should be gone after purge");
        assert!(!i_path2.exists(), "$I should be gone after purge");
        assert!(!file.exists(), "original file should stay gone after purge");
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn round_trip_directory_with_nested_and_readonly_files() {
        let tmp = TempDir::new("dir-roundtrip");
        let dir = tmp.path.join("cache-dir");
        let sub = dir.join("nested");
        fs::create_dir_all(&sub).expect("create nested dir");

        let f1 = dir.join("a.bin");
        let f2 = sub.join("readonly.bin");
        fs::write(&f1, [1u8; 1024]).expect("write f1");
        fs::write(&f2, [2u8; 2048]).expect("write f2");

        // Mark f2 read-only to ensure purge clears FILE_ATTRIBUTE_READONLY.
        let mut perms = fs::metadata(&f2).expect("meta").permissions();
        perms.set_readonly(true);
        fs::set_permissions(&f2, perms).expect("set readonly");

        let total = 1024 + 2048;
        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&dir, sample_now(), total)
            .expect("move dir to trash");
        let mut guard = TicketCleanup::new(ticket.clone());
        assert!(!dir.exists());

        let ticket = guard.disarm();
        trash.restore(&ticket).expect("restore dir");
        assert_eq!(fs::read(&f1).expect("read f1").len(), 1024);
        assert_eq!(fs::read(&f2).expect("read f2").len(), 2048);

        let ticket2 = trash
            .move_to_trash(&dir, sample_now(), total)
            .expect("move dir to trash again");
        let mut guard2 = TicketCleanup::new(ticket2.clone());
        let r_path2 = PathBuf::from(&ticket2.trash_path);
        let i_path2 = sibling_i_path(&r_path2).expect("sibling $I");

        let ticket2 = guard2.disarm();
        let freed = trash.purge(&ticket2).expect("purge dir");
        assert_eq!(freed, total);
        assert!(!r_path2.exists());
        assert!(!i_path2.exists());
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn restore_refused_when_original_path_exists() {
        let tmp = TempDir::new("restore-conflict");
        let file = tmp.path.join("occupied.txt");
        fs::write(&file, b"original content").expect("write original");

        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&file, sample_now(), 16)
            .expect("move_to_trash");
        let mut guard = TicketCleanup::new(ticket.clone());

        // Recreate a different file at the original path.
        fs::write(&file, b"new occupant").expect("write occupant");

        let err = trash
            .restore(&ticket)
            .expect_err("restore must fail when original exists");
        assert!(
            matches!(err, PortError::Io(_)),
            "expected Io error for occupied original path, got: {err:?}"
        );

        // Occupant must remain untouched and trashed entry must still be present.
        assert_eq!(fs::read(&file).expect("read occupant"), b"new occupant");
        let r_path = PathBuf::from(&ticket.trash_path);
        let i_path = sibling_i_path(&r_path).expect("sibling $I");
        assert!(r_path.exists());
        assert!(i_path.exists());

        let ticket = guard.disarm();
        let freed = trash.purge(&ticket).expect("cleanup purge");
        assert_eq!(freed, 16);
    }

    #[test]
    fn missing_paths_return_not_found() {
        let tmp = TempDir::new("missing");
        let missing = tmp.path.join("does-not-exist.txt");
        let trash = NativeTrash::default();

        let err = trash
            .move_to_trash(&missing, sample_now(), 0)
            .expect_err("missing source should fail");
        assert!(matches!(err, PortError::NotFound(_)));

        let fake_ticket = TrashTicket::new(
            missing.display().to_string(),
            tmp.path.join("$RNOPE00.txt").display().to_string(),
            sample_now(),
            0,
        );
        assert!(matches!(
            trash.restore(&fake_ticket),
            Err(PortError::NotFound(_))
        ));
        assert!(matches!(
            trash.purge(&fake_ticket),
            Err(PortError::NotFound(_))
        ));
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn junction_is_trashed_and_purged_without_following_target() {
        let outside = TempDir::new("junc-outside");
        let secret = outside.path.join("secret.txt");
        fs::write(&secret, b"must survive").expect("write secret");

        let root = TempDir::new("junc-root");
        let container = root.path.join("container");
        fs::create_dir_all(&container).expect("create container");
        let own_file = container.join("cache.dat");
        fs::write(&own_file, [7u8; 512]).expect("write cache.dat");

        let junction = container.join("escape-junction");
        create_junction(&junction, &outside.path);

        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&container, sample_now(), 512)
            .expect("trash container with junction");
        let mut guard = TicketCleanup::new(ticket.clone());

        assert!(!container.exists());
        assert_eq!(
            fs::read(&secret).expect("secret must survive trash"),
            b"must survive"
        );

        let ticket = guard.disarm();
        let freed = trash.purge(&ticket).expect("purge container with junction");
        assert_eq!(freed, 512, "purge must not count or delete junction target");
        assert_eq!(
            fs::read(&secret).expect("secret must survive purge"),
            b"must survive"
        );
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn direct_junction_is_trashed_and_purged_without_following_target() {
        let outside = TempDir::new("direct-junc-outside");
        let secret = outside.path.join("secret.txt");
        fs::write(&secret, b"do not touch").expect("write secret");

        let root = TempDir::new("direct-junc-root");
        let junction = root.path.join("direct-junction");
        create_junction(&junction, &outside.path);

        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&junction, sample_now(), 0)
            .expect("trash direct junction");
        let mut guard = TicketCleanup::new(ticket.clone());

        assert!(
            lstat_attributes(&junction).expect("lstat").is_none(),
            "junction itself should be removed"
        );
        assert_eq!(
            fs::read(&secret).expect("target must survive trash"),
            b"do not touch"
        );

        let ticket = guard.disarm();
        let freed = trash.purge(&ticket).expect("purge direct junction");
        assert_eq!(freed, 0);
        assert_eq!(
            fs::read(&secret).expect("target must survive purge"),
            b"do not touch"
        );
    }

    #[test]
    #[ignore = "uses the real Recycle Bin; run with --ignored"]
    fn long_path_over_260_chars_round_trip_and_purge() {
        let tmp = TempDir::new("longpath");
        let mut dir = tmp.path.clone();
        while dir.as_os_str().len() < 260 {
            dir = dir.join("segment_0123456789_abcdef");
        }
        let dir_ext = PathBuf::from(format!(r"\\?\{}", dir.display()));
        fs::create_dir_all(&dir_ext).expect("create deep long directory");

        let file = dir.join("deep-file.txt");
        let file_ext = PathBuf::from(format!(r"\\?\{}", file.display()));
        let payload = b"long path payload";
        fs::write(&file_ext, payload).expect("write long path file");
        assert!(
            file.as_os_str().len() > 260,
            "expected path > 260 chars, got {}",
            file.as_os_str().len()
        );

        let trash = NativeTrash::default();
        let ticket = trash
            .move_to_trash(&file, sample_now(), payload.len() as u64)
            .expect("trash long path file");
        let mut guard = TicketCleanup::new(ticket.clone());

        assert!(
            lstat_attributes(&file).expect("lstat").is_none(),
            "long path source should be gone after trash"
        );
        let r_path = PathBuf::from(&ticket.trash_path);
        let i_path = sibling_i_path(&r_path).expect("sibling $I");
        assert!(r_path.exists());
        assert!(i_path.exists());

        let ticket = guard.disarm();
        trash.restore(&ticket).expect("restore long path file");
        assert_eq!(
            fs::read(&file_ext).expect("read restored long path file"),
            payload
        );
        assert!(!r_path.exists());
        assert!(!i_path.exists());

        let ticket2 = trash
            .move_to_trash(&file, sample_now(), payload.len() as u64)
            .expect("trash long path file second time");
        let mut guard2 = TicketCleanup::new(ticket2.clone());
        let ticket2 = guard2.disarm();
        let freed = trash.purge(&ticket2).expect("purge long path file");
        assert_eq!(freed, payload.len() as u64);
    }

    #[test]
    fn parse_i_file_handles_v1_v2_and_malformed() {
        // v2 (Windows 10/11)
        let original = Path::new(r"C:\Users\tester\AppData\Local\Temp\demo.log");
        let v2_bytes = encode_i_file_v2(4096, 133_000_000_000_000_000, original);
        let parsed_v2 = parse_i_file(&v2_bytes).expect("parse v2");
        assert_eq!(parsed_v2.original_size, 4096);
        assert_eq!(parsed_v2.deletion_time_ticks, 133_000_000_000_000_000);
        assert_eq!(parsed_v2.original_path, original.to_string_lossy());

        // v1 (Vista/7/8)
        let mut v1_bytes = Vec::with_capacity(544);
        v1_bytes.extend_from_slice(&RECYCLE_BIN_I_VERSION_VISTA.to_le_bytes());
        v1_bytes.extend_from_slice(&123u64.to_le_bytes());
        v1_bytes.extend_from_slice(&130_000_000_000_000_000u64.to_le_bytes());
        let mut path_buf = [0u16; 260];
        for (i, u) in original.as_os_str().encode_wide().enumerate() {
            path_buf[i] = u;
        }
        for u in path_buf {
            v1_bytes.extend_from_slice(&u.to_le_bytes());
        }
        let parsed_v1 = parse_i_file(&v1_bytes).expect("parse v1");
        assert_eq!(parsed_v1.original_size, 123);
        assert_eq!(parsed_v1.deletion_time_ticks, 130_000_000_000_000_000);
        assert_eq!(parsed_v1.original_path, original.to_string_lossy());

        // Malformed / truncated
        assert!(parse_i_file(&[]).is_none());
        assert!(parse_i_file(&[0u8; 23]).is_none());
        assert!(parse_i_file(&v2_bytes[..30]).is_none());
    }

    #[test]
    fn test_root_round_trip_records_identity_and_never_follows_junctions() {
        let outside = TempDir::new("root-outside");
        let secret = outside.path.join("secret.txt");
        fs::write(&secret, b"must survive").expect("write secret");

        let tmp = TempDir::new("root-roundtrip");
        let trash = NativeTrash::with_root(tmp.path.join("test-trash"));
        let container = tmp.path.join("pip");
        fs::create_dir_all(&container).expect("create container");
        fs::write(container.join("cache.dat"), [7u8; 512]).expect("write cache.dat");
        create_junction(&container.join("escape-junction"), &outside.path);

        let ticket = trash
            .move_to_trash(&container, sample_now(), 512)
            .expect("move into the test trash");
        assert!(!container.exists());
        assert!(
            Path::new(&ticket.trash_path).starts_with(tmp.path.join("test-trash")),
            "{}",
            ticket.trash_path
        );
        let identity = ticket.identity.expect("identity recorded at trash time");
        let now = super::super::fs::NativeFileSystem
            .symlink_metadata(Path::new(&ticket.trash_path))
            .expect("lstat trashed entry")
            .identity;
        assert!(identity.same_object(&now));

        trash.restore(&ticket).expect("restore from the test trash");
        assert!(container.join("cache.dat").exists());

        // A second item with the same name gets a different entry.
        let again = trash
            .move_to_trash(&container, sample_now(), 512)
            .expect("trash again");
        trash.purge(&again).expect("purge");
        assert!(!Path::new(&again.trash_path).exists());
        assert_eq!(fs::read(&secret).expect("secret survives"), b"must survive");
    }
}
