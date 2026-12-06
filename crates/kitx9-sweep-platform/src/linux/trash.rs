use std::collections::HashMap;
use std::ffi::{CString, OsStr, OsString};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::mem::MaybeUninit;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Component, Path, PathBuf};

use kitx9_sweep_core::{FileIdentity, Timestamp, TrashTicket};
use kitx9_sweep_engine::ports::{FileSystem, PortError, PortResult, Trash};

use crate::common::env::env_path;

/// Maximum collision suffix attempts before giving up.
const MAX_COLLISION_ATTEMPTS: u32 = 100_000;

/// freedesktop.org trash (`$XDG_DATA_HOME/Trash`, per-volume `.Trash-$uid`).
///
/// With a root (tests only, see
/// [`TEST_TRASH_DIR_ENV`](crate::common::env::TEST_TRASH_DIR_ENV)), every item
/// goes to a freedesktop trash in that directory instead, whatever its volume.
#[derive(Debug, Clone, Default)]
pub struct NativeTrash {
    root: Option<PathBuf>,
}

impl NativeTrash {
    /// A trash directory standing in for the user's trash, for tests.
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    /// The user's trash (the default), or the test trash directory when
    /// `KITX9_SWEEP_TEST_TRASH_DIR` is set.
    pub fn from_env() -> Self {
        crate::common::env::test_trash_dir().map_or_else(Self::default, Self::with_root)
    }
}

/// Identity of the object at `path`, read the same way the file system port
/// reads it, or `None` when it cannot be read.
fn identity_at(path: &Path) -> Option<FileIdentity> {
    super::fs::NativeFileSystem
        .symlink_metadata(path)
        .ok()
        .map(|m| m.identity)
}

/// Resolved destination trash directory and optional mount topdir for relative
/// `.trashinfo` `Path=` encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TrashTarget {
    trash_dir: PathBuf,
    /// `None` for the home trash (encode absolute path); `Some(topdir)` for
    /// per-volume trash (encode path relative to `topdir`).
    topdir: Option<PathBuf>,
}

fn map_err(path: &Path, e: io::Error) -> PortError {
    let p = path.display().to_string();
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(p),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(p),
        _ => PortError::Io(format!("{p}: {e}")),
    }
}

fn current_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions and always succeeds.
    unsafe { libc::geteuid() }
}

/// Resolves the freedesktop home trash directory:
/// `$XDG_DATA_HOME/Trash` when `XDG_DATA_HOME` is set and absolute, else
/// `$HOME/.local/share/Trash`.
fn home_trash_dir() -> PortResult<PathBuf> {
    let data_home = env_path("XDG_DATA_HOME")
        .filter(|p| p.is_absolute())
        .or_else(|| {
            env_path("HOME")
                .filter(|p| p.is_absolute())
                .map(|h| h.join(".local/share"))
        })
        .ok_or_else(|| {
            PortError::Io("cannot determine XDG_DATA_HOME or HOME for trash directory".into())
        })?;
    Ok(data_home.join("Trash"))
}

/// Makes `path` absolute without following symlinks and strips trailing
/// separators / redundant `.` components.
fn normalize_no_follow(path: &Path) -> PortResult<PathBuf> {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| map_err(path, e))?
            .join(path)
    };
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    Ok(out)
}

/// Returns the device ID (`st_dev`) of the nearest existing ancestor of `path`.
/// Refuses if `path` itself exists and is a symlink.
fn existing_ancestor_dev(path: &Path) -> PortResult<u64> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if m.file_type().is_symlink() {
                return Err(PortError::IsLink(path.display().to_string()));
            }
            return Ok(m.dev());
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(map_err(path, e)),
    }

    let mut cur = path.parent();
    while let Some(dir) = cur {
        match fs::metadata(dir) {
            Ok(m) => return Ok(m.dev()),
            Err(e) if e.kind() == ErrorKind::NotFound => {
                cur = dir.parent();
            }
            Err(e) => return Err(map_err(dir, e)),
        }
    }
    Err(PortError::NotFound(path.display().to_string()))
}

/// Ensures `path` exists as a real directory (not a symlink) with `mode`.
fn ensure_dir_no_follow(path: &Path, mode: u32) -> PortResult<()> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            if m.file_type().is_symlink() {
                return Err(PortError::IsLink(path.display().to_string()));
            }
            if !m.file_type().is_dir() {
                return Err(PortError::Io(format!(
                    "expected directory, found non-directory: {}",
                    path.display()
                )));
            }
            return Ok(());
        }
        Err(e) if e.kind() == ErrorKind::NotFound => {}
        Err(e) => return Err(map_err(path, e)),
    }

    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        match fs::symlink_metadata(parent) {
            Ok(m) if m.file_type().is_symlink() => {
                // Allow OS-level ancestor symlinks outside the trash dir itself
                // only when they resolve to a directory.
                let target = fs::metadata(parent).map_err(|e| map_err(parent, e))?;
                if !target.is_dir() {
                    return Err(PortError::Io(format!(
                        "parent is not a directory: {}",
                        parent.display()
                    )));
                }
            }
            Ok(m) if m.file_type().is_dir() => {}
            Ok(_) => {
                return Err(PortError::Io(format!(
                    "parent is not a directory: {}",
                    parent.display()
                )));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                fs::create_dir_all(parent).map_err(|err| map_err(parent, err))?;
            }
            Err(e) => return Err(map_err(parent, e)),
        }
    }

    match DirBuilder::new().mode(mode).create(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => {
            let m = fs::symlink_metadata(path).map_err(|err| map_err(path, err))?;
            if m.file_type().is_symlink() {
                Err(PortError::IsLink(path.display().to_string()))
            } else if !m.file_type().is_dir() {
                Err(PortError::Io(format!(
                    "expected directory, found non-directory: {}",
                    path.display()
                )))
            } else {
                Ok(())
            }
        }
        Err(e) => Err(map_err(path, e)),
    }
}

/// Ensures `<trash_dir>`, `<trash_dir>/files`, and `<trash_dir>/info` exist as
/// real directories (never following symlinks) with mode `0700`.
fn ensure_trash_layout(trash_dir: &Path) -> PortResult<(PathBuf, PathBuf)> {
    ensure_dir_no_follow(trash_dir, 0o700)?;
    let files_dir = trash_dir.join("files");
    let info_dir = trash_dir.join("info");
    ensure_dir_no_follow(&files_dir, 0o700)?;
    ensure_dir_no_follow(&info_dir, 0o700)?;
    Ok((files_dir, info_dir))
}

/// Walks upward from `parent` without following symlinks to find the mount
/// point (`$topdir`) for `item_dev`.
fn find_topdir(parent: &Path, item_dev: u64) -> PathBuf {
    let mut cur = parent.to_path_buf();
    while let Some(next) = cur.parent() {
        if next == cur {
            break;
        }
        match fs::symlink_metadata(next) {
            Ok(m) if !m.file_type().is_symlink() && m.dev() == item_dev => {
                cur = next.to_path_buf();
            }
            _ => break,
        }
    }
    cur
}

/// Resolves the per-volume trash directory under `topdir` per the freedesktop
/// Trash specification:
/// 1. `$topdir/.Trash/$uid` if `$topdir/.Trash` exists, is a real directory
///    (not a symlink), and has the sticky bit set.
/// 2. Otherwise `$topdir/.Trash-$uid`.
fn resolve_topdir_trash(topdir: &Path, uid: u32) -> PathBuf {
    let shared = topdir.join(".Trash");
    if let Ok(meta) = fs::symlink_metadata(&shared)
        && !meta.file_type().is_symlink()
        && meta.file_type().is_dir()
        && (meta.mode() & libc::S_ISVTX) != 0
    {
        return shared.join(uid.to_string());
    }
    topdir.join(format!(".Trash-{uid}"))
}

fn select_trash_target(abs_path: &Path, item_dev: u64) -> PortResult<TrashTarget> {
    let home_trash = home_trash_dir()?;
    let home_dev = existing_ancestor_dev(&home_trash)?;
    if item_dev == home_dev {
        return Ok(TrashTarget {
            trash_dir: home_trash,
            topdir: None,
        });
    }

    let parent = abs_path
        .parent()
        .ok_or_else(|| PortError::Io(format!("cannot trash root path: {}", abs_path.display())))?;
    let topdir = find_topdir(parent, item_dev);
    let trash_dir = resolve_topdir_trash(&topdir, current_uid());
    Ok(TrashTarget {
        trash_dir,
        topdir: Some(topdir),
    })
}

/// Percent-encodes a Unix path per RFC 2396 / the freedesktop Trash spec.
/// `/` and unreserved ASCII characters (`A-Z`, `a-z`, `0-9`, `-`, `_`, `.`, `~`)
/// are kept verbatim; all other bytes are encoded as `%XX` (uppercase hex).
fn percent_encode_path(path: &Path) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let bytes = path.as_os_str().as_bytes();
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        if matches!(
            b,
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/'
        ) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0x0F) as usize] as char);
        }
    }
    out
}

/// Formats `ts` as `YYYY-MM-DDTHH:MM:SS` in local time per the freedesktop
/// Trash specification, falling back to UTC if `localtime_r` fails.
fn format_deletion_date(ts: Timestamp) -> String {
    let secs = ts.unix_ms().div_euclid(1000) as libc::time_t;
    let mut tm = MaybeUninit::<libc::tm>::uninit();

    // SAFETY: `secs` and `tm` point to valid aligned memory; `localtime_r` is
    // thread-safe and initializes `tm` on non-null return.
    let res = unsafe { libc::localtime_r(&secs, tm.as_mut_ptr()) };
    let tm = if !res.is_null() {
        // SAFETY: `localtime_r` returned non-null, so `tm` is initialized.
        unsafe { tm.assume_init() }
    } else {
        // SAFETY: `secs` and `tm` point to valid aligned memory; `gmtime_r` is
        // thread-safe and initializes `tm` on non-null return.
        let utc = unsafe { libc::gmtime_r(&secs, tm.as_mut_ptr()) };
        if utc.is_null() {
            return "1970-01-01T00:00:00".to_string();
        }
        // SAFETY: `gmtime_r` returned non-null, so `tm` is initialized.
        unsafe { tm.assume_init() }
    };

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec
    )
}

fn format_trashinfo(encoded_path: &str, deletion_date: &str) -> String {
    format!("[Trash Info]\nPath={encoded_path}\nDeletionDate={deletion_date}\n")
}

/// Atomically renames `src` to `dst` without overwriting an existing `dst` and
/// without following symlinks at either path.
fn rename_noreplace(src: &Path, dst: &Path) -> io::Result<()> {
    let c_src = CString::new(src.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "source path contains NUL"))?;
    let c_dst = CString::new(dst.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(ErrorKind::InvalidInput, "destination path contains NUL"))?;

    // SAFETY: `c_src` and `c_dst` are valid NUL-terminated C strings.
    // `SYS_renameat2` with `RENAME_NOREPLACE` atomically fails with `EEXIST` if
    // `dst` already exists and never follows symlinks at either path.
    let rc = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            c_src.as_ptr(),
            libc::AT_FDCWD,
            c_dst.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if rc == 0 {
        return Ok(());
    }

    let err = io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::ENOSYS | libc::EINVAL) => {
            // Fallback for filesystems that do not support `RENAME_NOREPLACE`.
            match fs::symlink_metadata(dst) {
                Ok(_) => Err(io::Error::new(
                    ErrorKind::AlreadyExists,
                    "destination already exists",
                )),
                Err(e) if e.kind() == ErrorKind::NotFound => fs::rename(src, dst),
                Err(e) => Err(e),
            }
        }
        _ => Err(err),
    }
}

fn candidate_name(base: &OsStr, attempt: u32) -> OsString {
    if attempt == 1 {
        base.to_os_string()
    } else {
        let mut name = base.to_os_string();
        name.push(format!(".{attempt}"));
        name
    }
}

fn info_file_name(entry_name: &OsStr) -> OsString {
    let mut name = entry_name.to_os_string();
    name.push(".trashinfo");
    name
}

/// Derives `<trash_dir>/info/<name>.trashinfo` from `<trash_dir>/files/<name>`.
fn info_path_for_trash_path(trash_path: &Path) -> PortResult<PathBuf> {
    let entry_name = trash_path.file_name().ok_or_else(|| {
        PortError::Io(format!(
            "invalid trash ticket path (missing file name): {}",
            trash_path.display()
        ))
    })?;
    let files_dir = trash_path.parent().ok_or_else(|| {
        PortError::Io(format!(
            "invalid trash ticket path (missing parent): {}",
            trash_path.display()
        ))
    })?;
    if files_dir.file_name() != Some(OsStr::new("files")) {
        return Err(PortError::Io(format!(
            "invalid trash ticket path (not under files/): {}",
            trash_path.display()
        )));
    }
    let trash_dir = files_dir.parent().ok_or_else(|| {
        PortError::Io(format!(
            "invalid trash ticket path (missing trash root): {}",
            trash_path.display()
        ))
    })?;
    Ok(trash_dir.join("info").join(info_file_name(entry_name)))
}

fn move_to_trash_in_target(
    abs_path: &Path,
    target: &TrashTarget,
    now: Timestamp,
    bytes_reclaimable: u64,
) -> PortResult<TrashTicket> {
    let base_name = abs_path.file_name().ok_or_else(|| {
        PortError::Io(format!(
            "cannot trash path without file name: {}",
            abs_path.display()
        ))
    })?;

    let (files_dir, info_dir) = ensure_trash_layout(&target.trash_dir)?;

    let encoded_path = match &target.topdir {
        Some(topdir) => match abs_path.strip_prefix(topdir) {
            Ok(rel) => percent_encode_path(rel),
            Err(_) => percent_encode_path(abs_path),
        },
        None => percent_encode_path(abs_path),
    };
    let deletion_date = format_deletion_date(now);
    let trashinfo_body = format_trashinfo(&encoded_path, &deletion_date);

    for attempt in 1..=MAX_COLLISION_ATTEMPTS {
        let name = candidate_name(base_name, attempt);
        let dest_file = files_dir.join(&name);
        let info_file = info_dir.join(info_file_name(&name));

        // Skip names that already have an entry in `files/`.
        match fs::symlink_metadata(&dest_file) {
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(map_err(&dest_file, e)),
        }

        // Per freedesktop spec, atomically create the `.trashinfo` file first
        // with `O_CREAT | O_EXCL` (plus `O_NOFOLLOW` to never follow links).
        let mut file = match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .custom_flags(libc::O_NOFOLLOW)
            .open(&info_file)
        {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(map_err(&info_file, e)),
        };

        if let Err(e) = file
            .write_all(trashinfo_body.as_bytes())
            .and_then(|()| file.flush())
        {
            let _ = fs::remove_file(&info_file);
            return Err(map_err(&info_file, e));
        }
        drop(file);

        match rename_noreplace(abs_path, &dest_file) {
            Ok(()) => {
                let mut ticket = TrashTicket::new(
                    abs_path.display().to_string(),
                    dest_file.display().to_string(),
                    now,
                    bytes_reclaimable,
                );
                ticket.identity = identity_at(&dest_file);
                return Ok(ticket);
            }
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {
                let _ = fs::remove_file(&info_file);
                continue;
            }
            Err(e) => {
                let _ = fs::remove_file(&info_file);
                return Err(map_err(abs_path, e));
            }
        }
    }

    Err(PortError::Io(format!(
        "exhausted unique trash names for {}",
        abs_path.display()
    )))
}

/// Permanently removes `path` without following any symlinks, returning the
/// allocated bytes actually freed (accounting for hardlinks).
fn remove_tree_no_follow(
    path: &Path,
    hardlinks: &mut HashMap<(u64, u64), (u64, u64)>,
) -> PortResult<u64> {
    let meta = fs::symlink_metadata(path).map_err(|e| map_err(path, e))?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        fs::remove_file(path).map_err(|e| map_err(path, e))?;
        return Ok(meta.blocks().saturating_mul(512));
    }

    if ft.is_dir() {
        let mut freed = 0u64;
        for entry in fs::read_dir(path).map_err(|e| map_err(path, e))? {
            let entry = entry.map_err(|e| map_err(path, e))?;
            freed = freed.saturating_add(remove_tree_no_follow(&entry.path(), hardlinks)?);
        }
        fs::remove_dir(path).map_err(|e| map_err(path, e))?;
        return Ok(freed.saturating_add(meta.blocks().saturating_mul(512)));
    }

    let alloc = meta.blocks().saturating_mul(512);
    let nlink = meta.nlink();
    fs::remove_file(path).map_err(|e| map_err(path, e))?;

    if nlink <= 1 {
        Ok(alloc)
    } else {
        let key = (meta.dev(), meta.ino());
        let entry = hardlinks.entry(key).or_insert((nlink, alloc));
        entry.0 = entry.0.saturating_sub(1);
        if entry.0 == 0 {
            let freed = entry.1;
            hardlinks.remove(&key);
            Ok(freed)
        } else {
            Ok(0)
        }
    }
}

impl Trash for NativeTrash {
    fn move_to_trash(
        &self,
        path: &Path,
        now: Timestamp,
        bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket> {
        let abs_path = normalize_no_follow(path)?;
        // Use `lstat` only: symlinks are trashed as the link itself.
        let meta = fs::symlink_metadata(&abs_path).map_err(|e| map_err(&abs_path, e))?;
        let target = match &self.root {
            Some(root) => TrashTarget {
                trash_dir: root.clone(),
                topdir: None,
            },
            None => select_trash_target(&abs_path, meta.dev())?,
        };
        move_to_trash_in_target(&abs_path, &target, now, bytes_reclaimable)
    }

    fn restore(&self, ticket: &TrashTicket) -> PortResult<()> {
        let trash_path = Path::new(&ticket.trash_path);
        let original_path = Path::new(&ticket.original_path);

        // Verify the trashed entry still exists (without following links).
        fs::symlink_metadata(trash_path).map_err(|e| map_err(trash_path, e))?;
        let info_path = info_path_for_trash_path(trash_path)?;

        // Refuse if the original path is occupied (including by a dangling link).
        match fs::symlink_metadata(original_path) {
            Ok(_) => {
                return Err(PortError::Io(format!(
                    "original path already exists: {}",
                    original_path.display()
                )));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(map_err(original_path, e)),
        }

        // Refuse if the immediate parent is a symlink.
        if let Some(parent) = original_path.parent()
            && !parent.as_os_str().is_empty()
        {
            match fs::symlink_metadata(parent) {
                Ok(m) if m.file_type().is_symlink() => {
                    return Err(PortError::IsLink(parent.display().to_string()));
                }
                Ok(m) if !m.file_type().is_dir() => {
                    return Err(PortError::Io(format!(
                        "original parent is not a directory: {}",
                        parent.display()
                    )));
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    fs::create_dir_all(parent).map_err(|err| map_err(parent, err))?;
                }
                Err(e) => return Err(map_err(parent, e)),
            }
        }

        rename_noreplace(trash_path, original_path).map_err(|e| {
            if e.kind() == ErrorKind::AlreadyExists {
                PortError::Io(format!(
                    "original path already exists: {}",
                    original_path.display()
                ))
            } else {
                map_err(original_path, e)
            }
        })?;

        match fs::remove_file(&info_path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(map_err(&info_path, e)),
        }
        Ok(())
    }

    fn purge(&self, ticket: &TrashTicket) -> PortResult<u64> {
        let trash_path = Path::new(&ticket.trash_path);
        let info_path = info_path_for_trash_path(trash_path)?;

        // Verify the trashed entry exists before removing anything.
        fs::symlink_metadata(trash_path).map_err(|e| map_err(trash_path, e))?;

        let mut hardlinks = HashMap::new();
        let freed = remove_tree_no_follow(trash_path, &mut hardlinks)?;

        match fs::remove_file(&info_path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(map_err(&info_path, e)),
        }
        Ok(freed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    static ENV_LOCK: Mutex<()> = Mutex::new(());
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-linux-trash-{label}-{}-{id}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// Runs `f` with `XDG_DATA_HOME` set to `xdg_data_home`, restoring the
    /// previous value afterwards.
    fn with_xdg_data_home<T>(xdg_data_home: &Path, f: impl FnOnce() -> T) -> T {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let prev = std::env::var_os("XDG_DATA_HOME");
        // SAFETY: Serialized by `ENV_LOCK` across all tests in this module.
        unsafe {
            std::env::set_var("XDG_DATA_HOME", xdg_data_home);
        }
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
        // SAFETY: Serialized by `ENV_LOCK` across all tests in this module.
        unsafe {
            match prev {
                Some(v) => std::env::set_var("XDG_DATA_HOME", v),
                None => std::env::remove_var("XDG_DATA_HOME"),
            }
        }
        match result {
            Ok(v) => v,
            Err(payload) => std::panic::resume_unwind(payload),
        }
    }

    #[test]
    fn move_to_trash_creates_freedesktop_layout_and_trashinfo() {
        let tmp = TempDir::new("basic");
        let xdg = tmp.path().join("xdg-data");
        let file = tmp.path().join("work/my file 100%.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, vec![b'a'; 8192]).unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000); // 2025-01-01T00:00:00Z
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default()
                .move_to_trash(&file, ts, 8192)
                .unwrap()
        });

        assert!(!file.exists());
        assert_eq!(ticket.original_path, file.display().to_string());
        assert_eq!(ticket.trashed_at, ts);
        assert_eq!(ticket.bytes_reclaimable, 8192);

        let trash_file = PathBuf::from(&ticket.trash_path);
        assert!(trash_file.starts_with(xdg.join("Trash/files")));
        assert_eq!(fs::read(&trash_file).unwrap(), vec![b'a'; 8192]);

        let info_file = info_path_for_trash_path(&trash_file).unwrap();
        assert!(info_file.starts_with(xdg.join("Trash/info")));
        let info = fs::read_to_string(&info_file).unwrap();
        assert!(info.starts_with("[Trash Info]\n"), "{info}");
        assert!(
            info.contains(&format!("Path={}\n", percent_encode_path(&file))),
            "{info}"
        );
        assert!(info.contains("my%20file%20100%25.txt\n"), "{info}");
        assert!(info.contains("DeletionDate="), "{info}");
        // Verify YYYY-MM-DDTHH:MM:SS length and separators.
        let date_line = info
            .lines()
            .find(|l| l.starts_with("DeletionDate="))
            .unwrap();
        let date_val = date_line.strip_prefix("DeletionDate=").unwrap();
        assert_eq!(date_val.len(), 19, "{date_val}");
        assert_eq!(&date_val[4..5], "-");
        assert_eq!(&date_val[7..8], "-");
        assert_eq!(&date_val[10..11], "T");
        assert_eq!(&date_val[13..14], ":");
        assert_eq!(&date_val[16..17], ":");
    }

    #[test]
    fn move_to_trash_assigns_unique_names_on_collision() {
        let tmp = TempDir::new("collision");
        let xdg = tmp.path().join("xdg-data");
        let a = tmp.path().join("dir1/dup.txt");
        let b = tmp.path().join("dir2/dup.txt");
        let c = tmp.path().join("dir3/dup.txt");
        for (p, content) in [(&a, "one"), (&b, "two"), (&c, "three")] {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let (t1, t2, t3) = with_xdg_data_home(&xdg, || {
            (
                NativeTrash::default().move_to_trash(&a, ts, 3).unwrap(),
                NativeTrash::default().move_to_trash(&b, ts, 3).unwrap(),
                NativeTrash::default().move_to_trash(&c, ts, 5).unwrap(),
            )
        });

        assert_ne!(t1.trash_path, t2.trash_path);
        assert_ne!(t2.trash_path, t3.trash_path);
        assert_ne!(t1.trash_path, t3.trash_path);
        assert!(t1.trash_path.ends_with("/files/dup.txt"));
        assert!(t2.trash_path.ends_with("/files/dup.txt.2"));
        assert!(t3.trash_path.ends_with("/files/dup.txt.3"));

        assert_eq!(fs::read_to_string(&t1.trash_path).unwrap(), "one");
        assert_eq!(fs::read_to_string(&t2.trash_path).unwrap(), "two");
        assert_eq!(fs::read_to_string(&t3.trash_path).unwrap(), "three");
        assert!(
            info_path_for_trash_path(Path::new(&t1.trash_path))
                .unwrap()
                .exists()
        );
        assert!(
            info_path_for_trash_path(Path::new(&t2.trash_path))
                .unwrap()
                .exists()
        );
        assert!(
            info_path_for_trash_path(Path::new(&t3.trash_path))
                .unwrap()
                .exists()
        );
    }

    #[test]
    fn restore_moves_entry_back_and_removes_trashinfo() {
        let tmp = TempDir::new("restore");
        let xdg = tmp.path().join("xdg-data");
        let dir = tmp.path().join("cache-dir");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("data.bin"), b"payload").unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default()
                .move_to_trash(&dir, ts, 4096)
                .unwrap()
        });
        let info_path = info_path_for_trash_path(Path::new(&ticket.trash_path)).unwrap();
        assert!(!dir.exists());
        assert!(info_path.exists());

        NativeTrash::default().restore(&ticket).unwrap();

        assert_eq!(fs::read(dir.join("data.bin")).unwrap(), b"payload");
        assert!(!Path::new(&ticket.trash_path).exists());
        assert!(!info_path.exists());
    }

    #[test]
    fn restore_refuses_when_original_exists_or_is_dangling_symlink() {
        let tmp = TempDir::new("restore-occupied");
        let xdg = tmp.path().join("xdg-data");
        let file = tmp.path().join("item.txt");
        fs::write(&file, "original").unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default().move_to_trash(&file, ts, 8).unwrap()
        });

        // Case 1: regular file occupies original path.
        fs::write(&file, "replacement").unwrap();
        let err = NativeTrash::default().restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::Io(_)), "{err:?}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "replacement");
        assert!(Path::new(&ticket.trash_path).exists());

        // Case 2: dangling symlink occupies original path.
        fs::remove_file(&file).unwrap();
        symlink("/nonexistent/kitx9-sweep/target", &file).unwrap();
        let err = NativeTrash::default().restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::Io(_)), "{err:?}");
        assert!(
            fs::symlink_metadata(&file)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(Path::new(&ticket.trash_path).exists());
    }

    #[test]
    fn purge_removes_files_entry_and_info_and_returns_freed_bytes() {
        let tmp = TempDir::new("purge");
        let xdg = tmp.path().join("xdg-data");
        let dir = tmp.path().join("purge-me");
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/blob.bin"), vec![0xAB; 16_384]).unwrap();

        // Also place an unrelated item in the same trash to verify purge only
        // deletes the ticket's entry.
        let other = tmp.path().join("keep-me.txt");
        fs::write(&other, "keep").unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let (ticket, other_ticket) = with_xdg_data_home(&xdg, || {
            (
                NativeTrash::default()
                    .move_to_trash(&dir, ts, 16_384)
                    .unwrap(),
                NativeTrash::default().move_to_trash(&other, ts, 4).unwrap(),
            )
        });
        let info_path = info_path_for_trash_path(Path::new(&ticket.trash_path)).unwrap();

        let freed = NativeTrash::default().purge(&ticket).unwrap();
        assert!(
            freed >= 16_384,
            "expected >= 16384 freed bytes, got {freed}"
        );
        assert!(!Path::new(&ticket.trash_path).exists());
        assert!(!info_path.exists());

        // Unrelated trashed item must remain untouched.
        assert!(Path::new(&other_ticket.trash_path).exists());
        assert!(
            info_path_for_trash_path(Path::new(&other_ticket.trash_path))
                .unwrap()
                .exists()
        );
    }

    #[test]
    fn symlink_is_trashed_and_purged_without_following_target() {
        let tmp = TempDir::new("symlink");
        let xdg = tmp.path().join("xdg-data");
        let target_dir = tmp.path().join("real-target");
        fs::create_dir_all(&target_dir).unwrap();
        let target_file = target_dir.join("secret.txt");
        fs::write(&target_file, "must survive").unwrap();

        let link = tmp.path().join("link-to-dir");
        symlink(&target_dir, &link).unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default().move_to_trash(&link, ts, 0).unwrap()
        });

        // The symlink moved into trash, while the target directory is untouched.
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(
            fs::symlink_metadata(&ticket.trash_path)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read_to_string(&target_file).unwrap(), "must survive");

        // Purging the trashed symlink removes only the link, never the target.
        NativeTrash::default().purge(&ticket).unwrap();
        assert!(fs::symlink_metadata(&ticket.trash_path).is_err());
        assert_eq!(fs::read_to_string(&target_file).unwrap(), "must survive");
    }

    #[test]
    fn purge_directory_containing_symlink_does_not_follow_link() {
        let tmp = TempDir::new("dir-with-symlink");
        let xdg = tmp.path().join("xdg-data");
        let outside = tmp.path().join("outside");
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.txt"), "do not delete").unwrap();

        let dir = tmp.path().join("trashing-dir");
        fs::create_dir_all(&dir).unwrap();
        symlink(&outside, dir.join("escape")).unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default().move_to_trash(&dir, ts, 0).unwrap()
        });
        NativeTrash::default().purge(&ticket).unwrap();

        assert_eq!(
            fs::read_to_string(outside.join("keep.txt")).unwrap(),
            "do not delete"
        );
    }

    #[test]
    fn refuses_symlinked_trash_directory() {
        let tmp = TempDir::new("symlink-trash-dir");
        let xdg = tmp.path().join("xdg-data");
        let elsewhere = tmp.path().join("elsewhere");
        fs::create_dir_all(&xdg).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();
        symlink(&elsewhere, xdg.join("Trash")).unwrap();

        let file = tmp.path().join("victim.txt");
        fs::write(&file, "stay").unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let err = with_xdg_data_home(&xdg, || {
            NativeTrash::default()
                .move_to_trash(&file, ts, 4)
                .unwrap_err()
        });
        assert!(matches!(err, PortError::IsLink(_)), "{err:?}");
        assert!(file.exists());
    }

    #[test]
    fn topdir_trash_uses_dot_trash_uid_and_relative_path() {
        let tmp = TempDir::new("topdir");
        let topdir = tmp.path().join("mnt");
        let file = topdir.join("sub/file name.txt");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, "mount-data").unwrap();

        let uid = current_uid();
        let trash_dir = resolve_topdir_trash(&topdir, uid);
        assert_eq!(trash_dir, topdir.join(format!(".Trash-{uid}")));

        let target = TrashTarget {
            trash_dir: trash_dir.clone(),
            topdir: Some(topdir.clone()),
        };
        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = move_to_trash_in_target(&file, &target, ts, 10).unwrap();

        assert!(Path::new(&ticket.trash_path).starts_with(trash_dir.join("files")));
        let info_path = info_path_for_trash_path(Path::new(&ticket.trash_path)).unwrap();
        let info = fs::read_to_string(&info_path).unwrap();
        assert!(
            info.contains("Path=sub/file%20name.txt\n"),
            "topdir trash must store relative Path without leading slash: {info}"
        );

        // Restore and purge work identically for topdir trash tickets.
        NativeTrash::default().restore(&ticket).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "mount-data");
    }

    #[test]
    fn topdir_trash_uses_sticky_shared_trash_dir_when_present() {
        let tmp = TempDir::new("topdir-sticky");
        let topdir = tmp.path().join("mnt");
        let shared = topdir.join(".Trash");
        fs::create_dir_all(&shared).unwrap();
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o1777)).unwrap();

        let uid = current_uid();
        assert_eq!(
            resolve_topdir_trash(&topdir, uid),
            shared.join(uid.to_string())
        );

        // Without sticky bit, must fall back to `.Trash-$uid`.
        fs::set_permissions(&shared, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(
            resolve_topdir_trash(&topdir, uid),
            topdir.join(format!(".Trash-{uid}"))
        );
    }

    #[test]
    fn percent_encode_preserves_slashes_and_encodes_special_bytes() {
        assert_eq!(
            percent_encode_path(Path::new("/home/user/my dir/100%_a-b.c~d")),
            "/home/user/my%20dir/100%25_a-b.c~d"
        );
        assert_eq!(percent_encode_path(Path::new("/tmp/a\nb")), "/tmp/a%0Ab");
    }

    #[test]
    fn missing_paths_return_not_found() {
        let tmp = TempDir::new("missing");
        let xdg = tmp.path().join("xdg-data");
        let missing = tmp.path().join("does-not-exist");
        let ts = Timestamp::from_unix_ms(1_735_689_600_000);

        let err = with_xdg_data_home(&xdg, || {
            NativeTrash::default()
                .move_to_trash(&missing, ts, 0)
                .unwrap_err()
        });
        assert!(matches!(err, PortError::NotFound(_)), "{err:?}");

        let fake_ticket = TrashTicket::new(
            missing.display().to_string(),
            xdg.join("Trash/files/missing").display().to_string(),
            ts,
            0,
        );
        assert!(matches!(
            NativeTrash::default().restore(&fake_ticket),
            Err(PortError::NotFound(_))
        ));
        assert!(matches!(
            NativeTrash::default().purge(&fake_ticket),
            Err(PortError::NotFound(_))
        ));
    }

    #[test]
    fn purge_accounts_for_external_and_internal_hardlinks() {
        let tmp = TempDir::new("hardlinks");
        let xdg = tmp.path().join("xdg-data");

        let external = tmp.path().join("external.bin");
        fs::write(&external, vec![0x11; 8192]).unwrap();

        let dir = tmp.path().join("dir");
        fs::create_dir_all(&dir).unwrap();
        // Hardlink to an external file: purging must report 0 freed for this file.
        fs::hard_link(&external, dir.join("shared.bin")).unwrap();
        // Pair of hardlinks both inside the trashed directory: purging frees its blocks once.
        let own_a = dir.join("own-a.bin");
        fs::write(&own_a, vec![0x22; 8192]).unwrap();
        let own_alloc = fs::symlink_metadata(&own_a).unwrap().blocks() * 512;
        fs::hard_link(&own_a, dir.join("own-b.bin")).unwrap();
        let dir_alloc = fs::symlink_metadata(&dir).unwrap().blocks() * 512;

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default()
                .move_to_trash(&dir, ts, own_alloc)
                .unwrap()
        });
        let freed = NativeTrash::default().purge(&ticket).unwrap();
        assert_eq!(freed, own_alloc + dir_alloc);
        assert!(external.exists());
    }

    #[test]
    fn restore_refuses_symlinked_parent_directory() {
        let tmp = TempDir::new("restore-symlink-parent");
        let xdg = tmp.path().join("xdg-data");
        let parent = tmp.path().join("orig-parent");
        let elsewhere = tmp.path().join("elsewhere");
        fs::create_dir_all(&parent).unwrap();
        fs::create_dir_all(&elsewhere).unwrap();

        let file = parent.join("item.txt");
        fs::write(&file, "data").unwrap();

        let ts = Timestamp::from_unix_ms(1_735_689_600_000);
        let ticket = with_xdg_data_home(&xdg, || {
            NativeTrash::default().move_to_trash(&file, ts, 4).unwrap()
        });

        // Replace the original parent directory with a symlink.
        fs::remove_dir(&parent).unwrap();
        symlink(&elsewhere, &parent).unwrap();

        let err = NativeTrash::default().restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::IsLink(_)), "{err:?}");
        assert!(Path::new(&ticket.trash_path).exists());
        assert!(!elsewhere.join("item.txt").exists());
    }

    #[test]
    fn test_root_holds_the_trash_and_tickets_record_identity() {
        let tmp = TempDir::new("test-root");
        let root = tmp.path().join("test-trash");
        let file = tmp.path().join("work/pip");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, b"cache").unwrap();
        let ts = Timestamp::from_unix_ms(1_735_689_600_000);

        let trash = NativeTrash::with_root(&root);
        let ticket = trash.move_to_trash(&file, ts, 5).unwrap();
        let landed = PathBuf::from(&ticket.trash_path);
        assert!(
            landed.starts_with(root.join("files")),
            "{}",
            ticket.trash_path
        );
        assert!(info_path_for_trash_path(&landed).unwrap().exists());

        let meta = fs::symlink_metadata(&landed).unwrap();
        let identity = ticket.identity.expect("identity recorded at trash time");
        assert_eq!((identity.device, identity.inode), (meta.dev(), meta.ino()));

        trash.restore(&ticket).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"cache");
    }
}
