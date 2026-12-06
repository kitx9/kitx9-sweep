use std::collections::HashMap;
use std::ffi::CString;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use kitx9_sweep_core::{FileIdentity, Timestamp, TrashTicket};
use kitx9_sweep_engine::ports::{FileSystem, PortError, PortResult, Trash};
use objc2::rc::{Retained, autoreleasepool};
use objc2_foundation::{NSError, NSFileManager, NSString, NSURL};

// Cocoa error codes from Foundation/FoundationErrors.h.
const NS_FILE_NO_SUCH_FILE_ERROR: isize = 4;
const NS_FILE_READ_NO_PERMISSION_ERROR: isize = 257;
const NS_FILE_READ_NO_SUCH_FILE_ERROR: isize = 260;
const NS_FILE_WRITE_NO_PERMISSION_ERROR: isize = 513;

/// Collision suffix attempts in a test trash directory before giving up.
const MAX_NAME_ATTEMPTS: u32 = 10_000;

/// `~/.Trash` via `NSFileManager` (`trashItemAtURL:resultingItemURL:error:`),
/// keeping Finder "Put Back" metadata intact and routing items on external
/// volumes to that volume's trash.
///
/// With a root (tests only, see
/// [`TEST_TRASH_DIR_ENV`](crate::common::env::TEST_TRASH_DIR_ENV)), items are
/// renamed into that directory instead and the user's Trash is never used.
#[derive(Debug, Clone, Default)]
pub struct NativeTrash {
    root: Option<PathBuf>,
}

impl NativeTrash {
    /// A plain directory standing in for the Trash, for tests.
    pub fn with_root(root: impl Into<PathBuf>) -> Self {
        Self {
            root: Some(root.into()),
        }
    }

    /// The user's Trash (the default), or the test trash directory when
    /// `KITX9_SWEEP_TEST_TRASH_DIR` is set.
    pub fn from_env() -> Self {
        crate::common::env::test_trash_dir().map_or_else(Self::default, Self::with_root)
    }
}

impl Trash for NativeTrash {
    fn move_to_trash(
        &self,
        path: &Path,
        now: Timestamp,
        bytes_reclaimable: u64,
    ) -> PortResult<TrashTicket> {
        // lstat only: never follow symlinks. A symlink is trashed as the link itself.
        let meta = fs::symlink_metadata(path).map_err(|e| map_io_err(path, e))?;
        let is_dir = meta.file_type().is_dir();

        let abs_path = absolutize_no_follow(path)?;
        let trash_path = match &self.root {
            Some(root) => move_into_dir(&abs_path, root)?,
            None => move_with_file_manager(path, &abs_path, is_dir)?,
        };

        let mut ticket = TrashTicket::new(
            path.display().to_string(),
            trash_path,
            now,
            bytes_reclaimable,
        );
        ticket.identity = identity_at(Path::new(&ticket.trash_path));
        Ok(ticket)
    }

    fn restore(&self, ticket: &TrashTicket) -> PortResult<()> {
        let trash_path = Path::new(&ticket.trash_path);
        let original_path = Path::new(&ticket.original_path);

        // Verify the trashed item still exists (without following symlinks).
        fs::symlink_metadata(trash_path).map_err(|e| map_io_err(trash_path, e))?;

        // Refuse to overwrite if anything (including a dangling symlink) now occupies
        // the original path.
        match fs::symlink_metadata(original_path) {
            Ok(_) => {
                return Err(PortError::Io(format!(
                    "original path already exists: {}",
                    original_path.display()
                )));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(map_io_err(original_path, e)),
        }

        rename_no_replace(trash_path, original_path).map_err(|e| match e {
            RenameError::Exists => PortError::Io(format!(
                "original path already exists: {}",
                original_path.display()
            )),
            RenameError::Port(e) => e,
        })
    }

    fn purge(&self, ticket: &TrashTicket) -> PortResult<u64> {
        let trash_path = Path::new(&ticket.trash_path);
        let meta = fs::symlink_metadata(trash_path).map_err(|e| map_io_err(trash_path, e))?;
        let ft = meta.file_type();

        if ft.is_symlink() {
            fs::remove_file(trash_path).map_err(|e| map_io_err(trash_path, e))?;
            return Ok(0);
        }

        if ft.is_dir() {
            let mut links = HashMap::new();
            let mut freed = purge_dir_no_follow(trash_path, &meta, &mut links)?;
            for info in links.values() {
                if info.seen >= info.nlink {
                    freed = freed.saturating_add(info.allocated);
                }
            }
            return Ok(freed);
        }

        let freed = if meta.nlink() <= 1 {
            allocated_bytes(&meta)
        } else {
            0
        };
        fs::remove_file(trash_path).map_err(|e| map_io_err(trash_path, e))?;
        Ok(freed)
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

/// Moves `abs_path` to the Trash with `NSFileManager` and returns where it
/// landed.
fn move_with_file_manager(path: &Path, abs_path: &Path, is_dir: bool) -> PortResult<String> {
    let abs_str = abs_path
        .to_str()
        .ok_or_else(|| PortError::Io(format!("path is not valid UTF-8: {}", path.display())))?;

    autoreleasepool(|_| -> PortResult<String> {
        let fm = NSFileManager::new();
        let ns_path = NSString::from_str(abs_str);
        let url = NSURL::fileURLWithPath_isDirectory(&ns_path, is_dir);
        let mut resulting_url: Option<Retained<NSURL>> = None;

        fm.trashItemAtURL_resultingItemURL_error(&url, Some(&mut resulting_url))
            .map_err(|err| map_ns_error(path, &err))?;

        resulting_url
            .and_then(|u| u.path())
            .map(|s| s.to_string())
            .ok_or_else(|| {
                PortError::Io(format!(
                    "NSFileManager returned no resulting trash path for {}",
                    path.display()
                ))
            })
    })
}

/// Renames `abs_path` into the test trash directory `root` under a free
/// name (`<name>`, then `<name>.2`, ...) and returns the new path. Never
/// follows links and never replaces an existing entry.
fn move_into_dir(abs_path: &Path, root: &Path) -> PortResult<String> {
    match fs::symlink_metadata(root) {
        Ok(m) if m.file_type().is_symlink() => {
            return Err(PortError::IsLink(root.display().to_string()));
        }
        Ok(m) if !m.is_dir() => {
            return Err(PortError::Io(format!(
                "test trash is not a directory: {}",
                root.display()
            )));
        }
        Ok(_) => {}
        Err(e) if e.kind() == ErrorKind::NotFound => {
            fs::create_dir_all(root).map_err(|e| map_io_err(root, e))?;
        }
        Err(e) => return Err(map_io_err(root, e)),
    }
    let base = abs_path.file_name().ok_or_else(|| {
        PortError::Io(format!(
            "cannot trash path without file name: {}",
            abs_path.display()
        ))
    })?;
    for attempt in 1..=MAX_NAME_ATTEMPTS {
        let mut name = base.to_os_string();
        if attempt > 1 {
            name.push(format!(".{attempt}"));
        }
        let dest = root.join(name);
        match rename_no_replace(abs_path, &dest) {
            Ok(()) => {
                return dest.to_str().map(str::to_owned).ok_or_else(|| {
                    PortError::Io(format!("path is not valid UTF-8: {}", dest.display()))
                });
            }
            Err(RenameError::Exists) => continue,
            Err(RenameError::Port(e)) => return Err(e),
        }
    }
    Err(PortError::Io(format!(
        "exhausted unique trash names for {}",
        abs_path.display()
    )))
}

#[derive(Debug, Clone, Copy)]
struct HardlinkInfo {
    seen: u64,
    nlink: u64,
    allocated: u64,
}

fn allocated_bytes(meta: &fs::Metadata) -> u64 {
    meta.blocks().saturating_mul(512)
}

/// Recursively deletes `dir` and all descendants without ever following symlinks,
/// returning the allocated bytes freed for single-link entries and recording
/// multi-link regular files in `links`.
fn purge_dir_no_follow(
    dir: &Path,
    dir_meta: &fs::Metadata,
    links: &mut HashMap<(u64, u64), HardlinkInfo>,
) -> PortResult<u64> {
    let mut freed: u64 = 0;

    for entry in fs::read_dir(dir).map_err(|e| map_io_err(dir, e))? {
        let entry = entry.map_err(|e| map_io_err(dir, e))?;
        let child = entry.path();
        let meta = match fs::symlink_metadata(&child) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(map_io_err(&child, e)),
        };
        let ft = meta.file_type();

        if ft.is_symlink() {
            fs::remove_file(&child).map_err(|e| map_io_err(&child, e))?;
        } else if ft.is_dir() {
            freed = freed.saturating_add(purge_dir_no_follow(&child, &meta, links)?);
        } else if ft.is_file() {
            if meta.nlink() <= 1 {
                freed = freed.saturating_add(allocated_bytes(&meta));
            } else {
                let info = links
                    .entry((meta.dev(), meta.ino()))
                    .or_insert(HardlinkInfo {
                        seen: 0,
                        nlink: meta.nlink(),
                        allocated: allocated_bytes(&meta),
                    });
                info.seen = info.seen.saturating_add(1);
            }
            fs::remove_file(&child).map_err(|e| map_io_err(&child, e))?;
        } else {
            freed = freed.saturating_add(allocated_bytes(&meta));
            fs::remove_file(&child).map_err(|e| map_io_err(&child, e))?;
        }
    }

    fs::remove_dir(dir).map_err(|e| map_io_err(dir, e))?;
    Ok(freed.saturating_add(allocated_bytes(dir_meta)))
}

/// Resolves relative paths against the current directory without resolving symlinks.
fn absolutize_no_follow(path: &Path) -> PortResult<PathBuf> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()
            .map_err(|e| map_io_err(path, e))?
            .join(path))
    }
}

enum RenameError {
    /// `dst` already exists.
    Exists,
    Port(PortError),
}

/// Atomically renames `src` to `dst`, failing if `dst` already exists.
fn rename_no_replace(src: &Path, dst: &Path) -> Result<(), RenameError> {
    let nul = |p: &Path| {
        RenameError::Port(PortError::Io(format!(
            "path contains interior NUL: {}",
            p.display()
        )))
    };
    let c_src = CString::new(src.as_os_str().as_bytes()).map_err(|_| nul(src))?;
    let c_dst = CString::new(dst.as_os_str().as_bytes()).map_err(|_| nul(dst))?;

    // SAFETY: `c_src` and `c_dst` are valid NUL-terminated C strings.
    // `RENAME_EXCL` atomically fails with `EEXIST` if `dst` already exists,
    // avoiding a TOCTOU race and never following a symlink at `src` or `dst`.
    let rc = unsafe { libc::renamex_np(c_src.as_ptr(), c_dst.as_ptr(), libc::RENAME_EXCL) };
    if rc == 0 {
        return Ok(());
    }

    let err = std::io::Error::last_os_error();
    match err.raw_os_error() {
        Some(libc::EEXIST) => Err(RenameError::Exists),
        Some(libc::ENOTSUP) => {
            // Some non-APFS/HFS+ filesystems do not support `RENAME_EXCL`:
            // check with `lstat` first, then rename.
            match fs::symlink_metadata(dst) {
                Ok(_) => Err(RenameError::Exists),
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    fs::rename(src, dst).map_err(|e| RenameError::Port(map_io_err(dst, e)))
                }
                Err(e) => Err(RenameError::Port(map_io_err(dst, e))),
            }
        }
        _ => Err(RenameError::Port(map_io_err(dst, err))),
    }
}

fn map_io_err(path: &Path, e: std::io::Error) -> PortError {
    let p = path.display().to_string();
    match e.kind() {
        ErrorKind::NotFound => PortError::NotFound(p),
        ErrorKind::PermissionDenied => PortError::PermissionDenied(p),
        _ => PortError::Io(format!("{p}: {e}")),
    }
}

fn map_ns_error(path: &Path, err: &NSError) -> PortError {
    let p = path.display().to_string();
    let domain = err.domain().to_string();
    let code = err.code();

    if domain == "NSCocoaErrorDomain" {
        match code {
            NS_FILE_NO_SUCH_FILE_ERROR | NS_FILE_READ_NO_SUCH_FILE_ERROR => {
                return PortError::NotFound(p);
            }
            NS_FILE_READ_NO_PERMISSION_ERROR | NS_FILE_WRITE_NO_PERMISSION_ERROR => {
                return PortError::PermissionDenied(p);
            }
            _ => {}
        }
    } else if domain == "NSPOSIXErrorDomain" {
        if code == libc::ENOENT as isize {
            return PortError::NotFound(p);
        }
        if code == libc::EACCES as isize || code == libc::EPERM as isize {
            return PortError::PermissionDenied(p);
        }
    }

    PortError::Io(format!("{p}: {}", err.localizedDescription()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Temp directory with automatic cleanup of both the temp dir and any
    /// leftover trashed paths if an assertion fails.
    struct TestEnv {
        dir: PathBuf,
        trash_paths: Vec<PathBuf>,
    }

    impl TestEnv {
        fn new(label: &str) -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "kitx9-sweep-macos-trash-{label}-{}-{n}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self {
                dir,
                trash_paths: Vec::new(),
            }
        }

        /// A trash rooted in this temp directory: never the user's Trash.
        fn trash(&self) -> NativeTrash {
            NativeTrash::with_root(self.dir.join(".trash"))
        }

        fn track_trash(&mut self, ticket: &TrashTicket) {
            self.trash_paths.push(PathBuf::from(&ticket.trash_path));
        }
    }

    impl Drop for TestEnv {
        fn drop(&mut self) {
            for p in &self.trash_paths {
                if let Ok(meta) = fs::symlink_metadata(p) {
                    if meta.file_type().is_dir() {
                        let _ = fs::remove_dir_all(p);
                    } else {
                        let _ = fs::remove_file(p);
                    }
                }
            }
            let _ = fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn file_trash_restore_purge_round_trip() {
        let mut env = TestEnv::new("file-round-trip");
        let trash = env.trash();
        file_round_trip(&mut env, &trash);
    }

    /// The same round trip through `NSFileManager` and the user's real
    /// Trash. Ignored by default: tests never touch the real trash unless
    /// asked to with `cargo test -- --ignored`.
    #[test]
    #[ignore = "moves a temp file through the user's real Trash"]
    fn file_round_trip_through_the_real_trash() {
        let mut env = TestEnv::new("file-round-trip-real");
        file_round_trip(&mut env, &NativeTrash::default());
    }

    fn file_round_trip(env: &mut TestEnv, trash: &NativeTrash) {
        let file = env.dir.join("cache.bin");
        let payload = vec![b'a'; 8192];
        fs::write(&file, &payload).unwrap();

        let expected_allocated = allocated_bytes(&fs::symlink_metadata(&file).unwrap());
        let now = Timestamp::from_unix_ms(1_700_000_000_000);

        // 1. Move to trash.
        let ticket = trash
            .move_to_trash(&file, now, expected_allocated)
            .expect("move_to_trash succeeds");
        env.track_trash(&ticket);

        assert_eq!(ticket.original_path, file.display().to_string());
        assert_eq!(ticket.trashed_at, now);
        assert_eq!(ticket.bytes_reclaimable, expected_allocated);
        let landed = fs::symlink_metadata(&ticket.trash_path).unwrap();
        let identity = ticket.identity.expect("identity recorded at trash time");
        assert_eq!(identity.inode, landed.ino());
        assert_eq!(identity.device, landed.dev());
        assert!(
            fs::symlink_metadata(&file).is_err(),
            "original path should be gone after trashing"
        );
        assert!(
            fs::symlink_metadata(&ticket.trash_path).is_ok(),
            "trashed item should exist at {}",
            ticket.trash_path
        );

        // 2. Restore from trash.
        trash.restore(&ticket).expect("restore succeeds");
        assert!(
            fs::symlink_metadata(&ticket.trash_path).is_err(),
            "trashed path should be gone after restore"
        );
        assert_eq!(fs::read(&file).unwrap(), payload);

        // 3. Trash again and purge.
        let ticket2 = trash
            .move_to_trash(&file, now, expected_allocated)
            .expect("second move_to_trash succeeds");
        env.track_trash(&ticket2);

        let freed = trash.purge(&ticket2).expect("purge succeeds");
        assert_eq!(freed, expected_allocated);
        assert!(
            freed >= 8192,
            "expected at least 8192 freed bytes, got {freed}"
        );
        assert!(
            fs::symlink_metadata(&ticket2.trash_path).is_err(),
            "trashed item should be gone after purge"
        );

        // 4. Purging again fails with NotFound.
        let err = trash.purge(&ticket2).unwrap_err();
        assert!(matches!(err, PortError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn restore_refused_when_original_exists_or_is_dangling_symlink() {
        let mut env = TestEnv::new("restore-conflict");
        let file = env.dir.join("item.txt");
        fs::write(&file, b"original content").unwrap();

        let now = Timestamp::from_unix_ms(1_700_000_000_001);
        let trash = env.trash();
        let ticket = trash.move_to_trash(&file, now, 4096).unwrap();
        env.track_trash(&ticket);

        // Recreate a file at the original path.
        fs::write(&file, b"replacement content").unwrap();
        let err = trash.restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::Io(_)), "{err:?}");
        assert_eq!(fs::read(&file).unwrap(), b"replacement content");
        assert!(fs::symlink_metadata(&ticket.trash_path).is_ok());

        // Replace with a dangling symlink at the original path: still refused.
        fs::remove_file(&file).unwrap();
        symlink("/nonexistent/kitx9-sweep/target", &file).unwrap();
        let err = trash.restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::Io(_)), "{err:?}");
        assert!(fs::symlink_metadata(&ticket.trash_path).is_ok());

        // Clean up trash entry.
        trash.purge(&ticket).unwrap();
    }

    #[test]
    fn restore_refused_when_trash_path_is_gone() {
        let mut env = TestEnv::new("restore-missing-trash");
        let file = env.dir.join("gone.txt");
        fs::write(&file, b"bye").unwrap();

        let now = Timestamp::from_unix_ms(1_700_000_000_002);
        let trash = env.trash();
        let ticket = trash.move_to_trash(&file, now, 4096).unwrap();
        env.track_trash(&ticket);

        trash.purge(&ticket).unwrap();

        let err = trash.restore(&ticket).unwrap_err();
        assert!(matches!(err, PortError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn directory_purge_does_not_follow_symlinks() {
        let mut env = TestEnv::new("dir-symlink");
        let outside_dir = env.dir.join("outside");
        fs::create_dir_all(&outside_dir).unwrap();
        let outside_file = outside_dir.join("keep.txt");
        fs::write(&outside_file, b"do not delete").unwrap();

        let target_dir = env.dir.join("to-trash");
        fs::create_dir_all(target_dir.join("nested")).unwrap();
        fs::write(target_dir.join("nested/data.bin"), vec![b'x'; 8192]).unwrap();
        symlink(&outside_dir, target_dir.join("link-to-outside")).unwrap();

        let now = Timestamp::from_unix_ms(1_700_000_000_003);
        let trash = env.trash();
        let ticket = trash.move_to_trash(&target_dir, now, 8192).unwrap();
        env.track_trash(&ticket);

        assert!(fs::symlink_metadata(&target_dir).is_err());
        assert_eq!(fs::read(&outside_file).unwrap(), b"do not delete");

        let freed = trash.purge(&ticket).unwrap();
        assert!(
            freed >= 8192,
            "expected at least 8192 freed bytes, got {freed}"
        );
        assert!(fs::symlink_metadata(&ticket.trash_path).is_err());
        assert_eq!(
            fs::read(&outside_file).unwrap(),
            b"do not delete",
            "symlink target outside trashed directory must remain untouched"
        );
    }

    #[test]
    fn top_level_symlink_is_trashed_and_purged_without_following() {
        let mut env = TestEnv::new("top-symlink");
        let target = env.dir.join("real.txt");
        fs::write(&target, b"real data").unwrap();
        let link = env.dir.join("link.txt");
        symlink(&target, &link).unwrap();

        let now = Timestamp::from_unix_ms(1_700_000_000_004);
        let trash = env.trash();
        let ticket = trash.move_to_trash(&link, now, 0).unwrap();
        env.track_trash(&ticket);

        assert!(fs::symlink_metadata(&link).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"real data");
        assert!(
            fs::symlink_metadata(&ticket.trash_path)
                .unwrap()
                .file_type()
                .is_symlink(),
            "trashed entry should still be a symlink"
        );

        let freed = trash.purge(&ticket).unwrap();
        assert_eq!(freed, 0);
        assert!(fs::symlink_metadata(&ticket.trash_path).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"real data");
    }

    #[test]
    fn move_to_trash_returns_not_found_for_missing_path() {
        let env = TestEnv::new("missing");
        let missing = env.dir.join("does-not-exist");
        let err = env
            .trash()
            .move_to_trash(&missing, Timestamp::from_unix_ms(0), 0)
            .unwrap_err();
        assert!(matches!(err, PortError::NotFound(_)), "{err:?}");
    }

    #[test]
    fn test_trash_reuses_free_names_and_never_replaces() {
        let mut env = TestEnv::new("names");
        let trash = env.trash();
        let file = env.dir.join("pip");
        let now = Timestamp::from_unix_ms(1_700_000_000_005);

        fs::write(&file, b"one").unwrap();
        let first = trash.move_to_trash(&file, now, 0).unwrap();
        env.track_trash(&first);
        fs::write(&file, b"two").unwrap();
        let second = trash.move_to_trash(&file, now, 0).unwrap();
        env.track_trash(&second);

        assert!(
            first.trash_path.ends_with("/.trash/pip"),
            "{}",
            first.trash_path
        );
        assert!(
            second.trash_path.ends_with("/.trash/pip.2"),
            "{}",
            second.trash_path
        );
        assert_eq!(fs::read(&first.trash_path).unwrap(), b"one");
        assert_eq!(fs::read(&second.trash_path).unwrap(), b"two");
        assert_ne!(first.identity, second.identity);

        // Once `pip` is gone, the name is free again: a later item lands
        // there with a different identity, which is what undo and purge
        // check before acting.
        trash.purge(&first).unwrap();
        fs::write(&file, b"three").unwrap();
        let third = trash.move_to_trash(&file, now, 0).unwrap();
        env.track_trash(&third);
        assert_eq!(third.trash_path, first.trash_path);
        assert_ne!(
            third.identity.map(|i| i.inode),
            first.identity.map(|i| i.inode)
        );
    }

    #[test]
    fn test_trash_root_that_is_a_symlink_is_refused() {
        let env = TestEnv::new("root-link");
        let real = env.dir.join("real");
        fs::create_dir_all(&real).unwrap();
        let link = env.dir.join("link");
        symlink(&real, &link).unwrap();
        let file = env.dir.join("f");
        fs::write(&file, b"x").unwrap();
        let err = NativeTrash::with_root(&link)
            .move_to_trash(&file, Timestamp::from_unix_ms(0), 0)
            .unwrap_err();
        assert!(matches!(err, PortError::IsLink(_)), "{err:?}");
        assert!(file.exists());
    }
}
