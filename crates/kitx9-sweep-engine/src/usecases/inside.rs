//! `largest_inside`: the biggest files and folders directly inside a "Check
//! first" item, so a person can see what it holds before ticking it.
//!
//! Read-only and bounded: the walk stops after a number of entries or a span
//! of time, never follows a link, and leaves out everything on the protected
//! list (the user's exclusions included). It only answers for items of the
//! latest scan, so a surface cannot use it to list any folder it likes.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use kitx9_sweep_core::{Item, Risk};

use crate::ports::{EntryKind, FsMeta, PortError};
use crate::{Engine, EngineError, Guard};

/// How many files and folders are named.
pub const LARGEST_SHOWN: usize = 5;

/// How far one walk may go.
#[derive(Debug, Clone, Copy)]
pub struct InsideLimits {
    /// Directory entries looked at, in all.
    pub max_entries: u64,
    /// Time spent opening folders; the item's own folder is always read.
    pub max_time: Duration,
}

impl Default for InsideLimits {
    fn default() -> Self {
        Self {
            max_entries: 100_000,
            max_time: Duration::from_millis(1500),
        }
    }
}

/// A file or folder directly inside the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsideEntry {
    pub path: PathBuf,
    pub is_dir: bool,
    /// Bytes allocated on disk, everything below a folder included.
    pub bytes: u64,
}

/// What [`Engine::largest_inside`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LargestInside {
    /// Largest first, at most [`LARGEST_SHOWN`].
    pub entries: Vec<InsideEntry>,
    /// `false` when a limit or an unreadable folder stopped the count: the
    /// sizes are then "at least this much".
    pub complete: bool,
}

impl LargestInside {
    fn nothing() -> Self {
        Self {
            entries: Vec::new(),
            complete: true,
        }
    }
}

impl Engine {
    /// The largest files and folders directly inside the "Check first" item
    /// at `path` in the latest scan; `None` when the latest scan has no such
    /// item. An item that is a single file, or is gone, has nothing inside.
    pub fn largest_inside(
        &self,
        path: &str,
        limits: InsideLimits,
    ) -> Result<Option<LargestInside>, EngineError> {
        if self.check_first_item(|item| item.path == path)?.is_none() {
            return Ok(None);
        }
        let guard = self.active_guard()?;
        let root = Path::new(path);
        if guard.protects_entry(root) {
            return Ok(Some(LargestInside::nothing()));
        }
        match self.ports().fs.symlink_metadata(root) {
            Ok(meta) if meta.kind == EntryKind::Dir => {}
            Ok(_) | Err(PortError::NotFound(_)) => return Ok(Some(LargestInside::nothing())),
            Err(e) => return Err(e.into()),
        }
        Ok(Some(self.walk_inside(&guard, root, limits)?))
    }

    /// Whether `path` is something [`Engine::largest_inside`] may name: it is
    /// directly inside a "Check first" item of the latest scan, is not
    /// protected and is not a link. A surface asks this before it shows such
    /// a path in the file manager.
    pub fn is_inside_check_first_item(&self, path: &str) -> Result<bool, EngineError> {
        let path = Path::new(path);
        // `file_name` is `None` for a path ending in `..`.
        let (Some(parent), Some(_)) = (path.parent(), path.file_name()) else {
            return Ok(false);
        };
        if self
            .check_first_item(|item| Path::new(&item.path) == parent)?
            .is_none()
            || self.active_guard()?.protects_entry(path)
        {
            return Ok(false);
        }
        Ok(self
            .ports()
            .fs
            .symlink_metadata(path)
            .is_ok_and(|meta| meta.kind != EntryKind::Link))
    }

    fn check_first_item(
        &self,
        wanted: impl Fn(&Item) -> bool,
    ) -> Result<Option<Item>, EngineError> {
        Ok(self.latest_scan()?.and_then(|record| {
            record
                .items
                .into_iter()
                .find(|item| item.risk == Risk::UserData && wanted(item))
        }))
    }

    /// Breadth first, so that when a limit is hit every folder has had its
    /// upper levels counted, not only the first ones listed.
    fn walk_inside(
        &self,
        guard: &Guard,
        root: &Path,
        limits: InsideLimits,
    ) -> Result<LargestInside, EngineError> {
        let started = Instant::now();
        let fs = &self.ports().fs;
        let mut found: Vec<InsideEntry> = Vec::new();
        let mut complete = true;
        let mut visited = 0u64;
        // A file with several links is counted the first time it is seen.
        let mut seen: HashSet<(u64, u64)> = HashSet::new();
        let mut size_of = |meta: &FsMeta| {
            let id = meta.identity;
            if meta.kind == EntryKind::File && id.nlink > 1 && !seen.insert((id.device, id.inode)) {
                0
            } else {
                meta.allocated
            }
        };
        // Folders still to open, each with the entry of `found` it adds to.
        let mut queue: VecDeque<(usize, PathBuf)> = VecDeque::new();

        for entry in fs.read_dir(root)? {
            visited += 1;
            if visited > limits.max_entries {
                complete = false;
                break;
            }
            if entry.meta.kind == EntryKind::Link || guard.protects_entry(&entry.path) {
                continue;
            }
            let is_dir = entry.meta.kind == EntryKind::Dir;
            if is_dir {
                queue.push_back((found.len(), entry.path.clone()));
            }
            found.push(InsideEntry {
                bytes: size_of(&entry.meta),
                path: entry.path,
                is_dir,
            });
        }

        'walk: while let Some((slot, dir)) = queue.pop_front() {
            if started.elapsed() >= limits.max_time {
                complete = false;
                break;
            }
            let entries = match fs.read_dir(&dir) {
                Ok(entries) => entries,
                // Gone, or swapped for a link, since it was listed.
                Err(PortError::NotFound(_) | PortError::IsLink(_)) => continue,
                Err(_) => {
                    complete = false;
                    continue;
                }
            };
            for entry in entries {
                visited += 1;
                if visited > limits.max_entries {
                    complete = false;
                    break 'walk;
                }
                if entry.meta.kind == EntryKind::Link || guard.protects_entry(&entry.path) {
                    continue;
                }
                found[slot].bytes = found[slot].bytes.saturating_add(size_of(&entry.meta));
                if entry.meta.kind == EntryKind::Dir {
                    queue.push_back((slot, entry.path));
                }
            }
        }

        found.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
        found.truncate(LARGEST_SHOWN);
        Ok(LargestInside {
            entries: found,
            complete,
        })
    }
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::UserSettings;

    use super::*;
    use crate::testing::FakeWorld;
    use crate::usecases::scan::ScanRequest;

    const ARCHIVES: &str = "/Users/u/Library/Developer/Xcode/Archives";
    const DERIVED: &str = "/Users/u/Library/Developer/Xcode/DerivedData";
    const BLOCK: u64 = 4096;

    /// A scanned macOS home: Xcode archives (Check first) and build files.
    fn world(extra: impl Fn(&FakeWorld)) -> FakeWorld {
        let w = FakeWorld::macos();
        w.fs.add_file(format!("{ARCHIVES}/2026-01/App.xcarchive/bin"), 3 * BLOCK);
        w.fs.add_file(format!("{ARCHIVES}/2026-02/App.xcarchive/bin"), 9 * BLOCK);
        w.fs.add_file(format!("{ARCHIVES}/notes.txt"), BLOCK);
        w.fs.add_file(format!("{DERIVED}/App/index"), BLOCK);
        extra(&w);
        w.engine
            .scan_and_save(&ScanRequest::default())
            .expect("scan");
        w
    }

    fn largest(w: &FakeWorld, limits: InsideLimits) -> LargestInside {
        w.engine
            .largest_inside(ARCHIVES, limits)
            .expect("walk")
            .expect("a Check-first item")
    }

    fn named(found: &LargestInside) -> Vec<(String, u64)> {
        found
            .entries
            .iter()
            .map(|e| {
                let name = e.path.file_name().unwrap().to_string_lossy().into_owned();
                (name, e.bytes)
            })
            .collect()
    }

    #[test]
    fn names_files_and_folders_largest_first_with_everything_below() {
        let w = world(|_| {});
        let found = largest(&w, InsideLimits::default());
        assert_eq!(
            named(&found),
            [
                ("2026-02".to_owned(), 9 * BLOCK),
                ("2026-01".to_owned(), 3 * BLOCK),
                ("notes.txt".to_owned(), BLOCK),
            ]
        );
        assert!(found.complete);
        assert!(found.entries[0].is_dir);
        assert!(!found.entries[2].is_dir);
    }

    #[test]
    fn names_at_most_five() {
        let w = world(|w| {
            for n in 1..=7 {
                w.fs.add_file(format!("{ARCHIVES}/file-{n}"), (20 + n) * BLOCK);
            }
        });
        let found = largest(&w, InsideLimits::default());
        assert_eq!(found.entries.len(), LARGEST_SHOWN);
        assert_eq!(named(&found)[0], ("file-7".to_owned(), 27 * BLOCK));
    }

    #[test]
    fn never_follows_or_names_a_link() {
        let w = world(|w| {
            w.fs.add_link(format!("{ARCHIVES}/shortcut"));
            w.fs.add_link(format!("{ARCHIVES}/2026-01/shortcut"));
        });
        let found = largest(&w, InsideLimits::default());
        assert!(named(&found).iter().all(|(name, _)| name != "shortcut"));
        assert!(
            !w.engine
                .is_inside_check_first_item(&format!("{ARCHIVES}/shortcut"))
                .unwrap()
        );
    }

    #[test]
    fn leaves_out_what_is_protected_or_excluded() {
        let w = world(|w| {
            w.fs.add_file(format!("{ARCHIVES}/Cookies"), 50 * BLOCK);
            w.fs.add_file(format!("{ARCHIVES}/2026-01/id_ed25519"), 50 * BLOCK);
            w.fs.add_file(format!("{ARCHIVES}/keep/big"), 50 * BLOCK);
        });
        w.engine
            .set_settings(UserSettings {
                exclusions: vec![format!("{ARCHIVES}/keep").into()],
                ..UserSettings::default()
            })
            .expect("settings");
        let found = largest(&w, InsideLimits::default());
        assert_eq!(
            named(&found),
            [
                ("2026-02".to_owned(), 9 * BLOCK),
                ("2026-01".to_owned(), 3 * BLOCK),
                ("notes.txt".to_owned(), BLOCK),
            ]
        );
        for hidden in ["Cookies", "keep"] {
            let path = format!("{ARCHIVES}/{hidden}");
            assert!(!w.engine.is_inside_check_first_item(&path).unwrap());
        }
    }

    #[test]
    fn stops_at_the_entry_limit_and_says_so() {
        let w = world(|_| {});
        // The three entries of the item itself, and nothing below them.
        let found = largest(
            &w,
            InsideLimits {
                max_entries: 3,
                ..InsideLimits::default()
            },
        );
        assert!(!found.complete);
        assert_eq!(named(&found)[0], ("notes.txt".to_owned(), BLOCK));
        assert_eq!(found.entries.len(), 3);
    }

    #[test]
    fn stops_at_the_time_limit_and_says_so() {
        let w = world(|_| {});
        let found = largest(
            &w,
            InsideLimits {
                max_time: Duration::ZERO,
                ..InsideLimits::default()
            },
        );
        assert!(!found.complete);
        // The item's own folder is read; no folder below it is opened.
        assert_eq!(named(&found)[0], ("notes.txt".to_owned(), BLOCK));
    }

    #[test]
    fn an_unreadable_folder_makes_the_count_partial() {
        let w = world(|_| {});
        w.fs.deny(format!("{ARCHIVES}/2026-02"));
        let found = largest(&w, InsideLimits::default());
        assert!(!found.complete);
        assert_eq!(named(&found)[0], ("2026-01".to_owned(), 3 * BLOCK));
    }

    #[test]
    fn counts_a_hardlinked_file_once() {
        let w = world(|w| {
            w.fs.add_hardlink(
                format!("{ARCHIVES}/2026-02/App.xcarchive/copy"),
                format!("{ARCHIVES}/2026-02/App.xcarchive/bin"),
            );
        });
        let found = largest(&w, InsideLimits::default());
        assert_eq!(named(&found)[0], ("2026-02".to_owned(), 9 * BLOCK));
    }

    #[test]
    fn answers_only_for_check_first_items_of_the_latest_scan() {
        let w = world(|_| {});
        for path in [DERIVED, "/Users/u/Library", "/etc"] {
            let found = w
                .engine
                .largest_inside(path, InsideLimits::default())
                .unwrap();
            assert_eq!(found, None, "{path}");
        }
        let inside = |path: String| w.engine.is_inside_check_first_item(&path).unwrap();
        assert!(inside(format!("{ARCHIVES}/2026-01")));
        assert!(!inside(format!("{ARCHIVES}/2026-01/App.xcarchive")));
        assert!(!inside(format!("{ARCHIVES}/missing")));
        assert!(!inside(format!("{ARCHIVES}/..")));
        assert!(!inside(format!("{DERIVED}/App")));
        assert!(!inside(ARCHIVES.to_owned()));
    }
}
