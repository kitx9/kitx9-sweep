use std::path::PathBuf;

/// Reads an environment variable as a path, treating empty as unset.
pub fn env_path(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Environment variable that redirects the trash adapters into a plain
/// directory instead of the user's trash (`~/.Trash`, the Recycle Bin or the
/// freedesktop trash). For tests only: the end-to-end tests set it so that
/// `apply`, `undo` and `purge` never touch the developer's real trash.
pub const TEST_TRASH_DIR_ENV: &str = "KITX9_SWEEP_TEST_TRASH_DIR";

/// The test trash directory from [`TEST_TRASH_DIR_ENV`], if set to an
/// absolute path. A relative value is ignored.
pub fn test_trash_dir() -> Option<PathBuf> {
    env_path(TEST_TRASH_DIR_ENV).filter(|p| p.is_absolute())
}
