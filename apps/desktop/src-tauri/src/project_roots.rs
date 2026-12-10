//! Where the consumer scan looks for projects.
//!
//! The user's own folders (Settings) win. With none saved, the folders people
//! commonly keep code in are used when they exist. Neither the home folder nor
//! a folder that holds it is ever a root: walking it would crawl everything the
//! user owns.

use std::path::{Path, PathBuf};

use kitx9_sweep_core::Os;

/// Folders under home that commonly hold projects, in the order they are
/// offered. Names are matched as written; on a case-insensitive file system
/// `Projects` and `projects` are the same folder and are listed once.
const COMMON: &[&str] = &[
    "Developer",
    "Projects",
    "projects",
    "code",
    "Code",
    "src",
    "repos",
    "workspace",
    "IdeaProjects",
    "StudioProjects",
];

/// Visual Studio's default clone folder; Windows only.
const WINDOWS_ONLY: &[&str] = &["source/repos"];

/// The common project folders under `home` that exist as real folders
/// (`is_dir` must answer false for links, which a scan never follows).
pub(crate) fn detect(home: &Path, os: Os, is_dir: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let extra = if os == Os::Windows { WINDOWS_ONLY } else { &[] };
    let mut found: Vec<PathBuf> = Vec::new();
    for name in COMMON.iter().chain(extra) {
        let path = home.join(name);
        if path == home || !is_dir(&path) || contains(os, &found, &path) {
            continue;
        }
        found.push(path);
    }
    found
}

/// The roots to scan: `saved` when it holds anything usable, else the
/// detected ones. A saved folder that is or holds the home folder is dropped
/// (Settings refuses it, but the file can be edited by hand).
pub(crate) fn effective(
    saved: &[PathBuf],
    home: Option<&Path>,
    os: Os,
    is_dir: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in saved {
        let holds_home = home.is_some_and(|h| h.ancestors().any(|a| same(os, a, root)));
        if holds_home || contains(os, &roots, root) {
            continue;
        }
        roots.push(root.clone());
    }
    if roots.is_empty()
        && let Some(home) = home
    {
        return detect(home, os, is_dir);
    }
    roots
}

fn same(os: Os, a: &Path, b: &Path) -> bool {
    if os.case_insensitive() {
        // By component, so a trailing separator makes no difference.
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        lower(a) == lower(b)
    } else {
        a == b
    }
}

fn contains(os: Os, list: &[PathBuf], path: &Path) -> bool {
    list.iter().any(|p| same(os, p, path))
}

/// A real folder, not a link to one.
pub(crate) fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exists(dirs: &'static [&'static str]) -> impl Fn(&Path) -> bool {
        move |p| dirs.iter().any(|d| Path::new(d) == p)
    }

    #[test]
    fn detects_only_existing_common_folders_in_order() {
        let got = detect(
            Path::new("/home/u"),
            Os::Linux,
            exists(&["/home/u/code", "/home/u/Developer", "/home/u/Documents"]),
        );
        assert_eq!(
            got,
            [
                PathBuf::from("/home/u/Developer"),
                PathBuf::from("/home/u/code")
            ]
        );
    }

    #[test]
    fn never_offers_the_home_folder_or_unknown_names() {
        let got = detect(Path::new("/home/u"), Os::Linux, |_| true);
        assert!(!got.contains(&PathBuf::from("/home/u")));
        assert!(!got.contains(&PathBuf::from("/home/u/Documents")));
        assert!(got.contains(&PathBuf::from("/home/u/IdeaProjects")));
        assert!(got.contains(&PathBuf::from("/home/u/StudioProjects")));
        // The Windows-only folder is not offered elsewhere.
        assert!(!got.contains(&PathBuf::from("/home/u/source/repos")));
    }

    #[test]
    fn source_repos_is_offered_on_windows_only() {
        let all = |_: &Path| true;
        let win = detect(Path::new("C:/Users/u"), Os::Windows, all);
        assert!(win.contains(&PathBuf::from("C:/Users/u").join("source/repos")));
        let mac = detect(Path::new("/Users/u"), Os::Macos, all);
        assert!(!mac.iter().any(|p| p.ends_with("source/repos")));
    }

    #[test]
    fn case_variants_are_one_folder_on_a_case_insensitive_system() {
        let got = detect(Path::new("/Users/u"), Os::Macos, |p| {
            p.ends_with("Projects") || p.ends_with("projects")
        });
        assert_eq!(got, [PathBuf::from("/Users/u/Projects")]);
        // Linux keeps both, they are different folders there.
        let got = detect(Path::new("/home/u"), Os::Linux, |p| {
            p.ends_with("Projects") || p.ends_with("projects")
        });
        assert_eq!(got.len(), 2);
    }

    #[test]
    fn saved_roots_win_and_home_is_dropped() {
        let home = Path::new("/home/u");
        let saved = [
            PathBuf::from("/home/u"),
            PathBuf::from("/work/repos"),
            PathBuf::from("/work/repos"),
        ];
        let got = effective(&saved, Some(home), Os::Linux, |_| true);
        assert_eq!(got, [PathBuf::from("/work/repos")]);
    }

    #[test]
    fn folders_that_hold_the_home_folder_are_dropped() {
        let saved = [
            PathBuf::from("/"),
            PathBuf::from("/Users"),
            PathBuf::from("/users/U/"),
            PathBuf::from("/Users/u/code"),
            PathBuf::from("/Users/uu"),
        ];
        let got = effective(&saved, Some(Path::new("/Users/u")), Os::Macos, |_| true);
        assert_eq!(
            got,
            [PathBuf::from("/Users/u/code"), PathBuf::from("/Users/uu")]
        );
    }

    #[test]
    fn no_usable_saved_roots_falls_back_to_detection() {
        let home = Path::new("/home/u");
        let dirs = exists(&["/home/u/src"]);
        assert_eq!(
            effective(&[], Some(home), Os::Linux, &dirs),
            [PathBuf::from("/home/u/src")]
        );
        // Only the home folder saved: nothing usable, so detect.
        assert_eq!(
            effective(&[home.to_owned()], Some(home), Os::Linux, &dirs),
            [PathBuf::from("/home/u/src")]
        );
        assert!(effective(&[], None, Os::Linux, &dirs).is_empty());
    }
}
