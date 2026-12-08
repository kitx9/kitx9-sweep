//! macOS-specific environment probes for `doctor`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use kitx9_sweep_engine::ports::PortResult;

use crate::{FullDiskAccessStatus, LocalSnapshotsStatus, VolumeSpace};

/// TCC-protected directories under `$HOME` probed to detect Full Disk Access.
const TCC_PROBE_SUBDIRS: &[&str] = &["Library/Safari", "Library/Mail"];

pub fn volume_space(path: &Path) -> PortResult<VolumeSpace> {
    crate::unix::fs::volume_space(path)
}

/// Where the volume holding `path` is mounted. The home folder lives on the
/// Data volume (`/System/Volumes/Data`), which `statfs` names directly.
pub fn volume_mount_point(path: &Path) -> PortResult<PathBuf> {
    crate::unix::fs::mount_point_by_statfs(path)
}

pub fn check_full_disk_access() -> Option<FullDiskAccessStatus> {
    let home = crate::common::env::env_path("HOME")?;
    let candidates: Vec<PathBuf> = TCC_PROBE_SUBDIRS.iter().map(|sub| home.join(sub)).collect();
    Some(probe_tcc_paths(&candidates))
}

fn probe_tcc_paths(paths: &[PathBuf]) -> FullDiskAccessStatus {
    let mut saw_missing = false;
    for path in paths {
        // Never follow symlinks when probing TCC-protected paths.
        let meta = match fs::symlink_metadata(path) {
            Ok(m) => m,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                saw_missing = true;
                continue;
            }
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
            continue;
        }
        match fs::read_dir(path) {
            Ok(_) => return FullDiskAccessStatus::Granted,
            Err(e) if e.kind() == ErrorKind::PermissionDenied => {
                saw_missing = true;
            }
            Err(_) => continue,
        }
    }
    if saw_missing {
        FullDiskAccessStatus::Denied
    } else {
        FullDiskAccessStatus::Unknown
    }
}

pub fn check_local_snapshots() -> Option<LocalSnapshotsStatus> {
    let out = match Command::new("tmutil")
        .args(["listlocalsnapshots", "/"])
        .output()
    {
        Ok(o) => o,
        Err(e) => return Some(LocalSnapshotsStatus::Unavailable(e.to_string())),
    };
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        let detail = if stderr.is_empty() {
            format!("tmutil exited with {}", out.status)
        } else {
            stderr
        };
        return Some(LocalSnapshotsStatus::Unavailable(detail));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let snapshots = parse_tmutil_snapshots(&stdout);
    if snapshots.is_empty() {
        Some(LocalSnapshotsStatus::None)
    } else {
        Some(LocalSnapshotsStatus::Present(snapshots.len()))
    }
}

fn parse_tmutil_snapshots(stdout: &str) -> Vec<String> {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty() && !line.starts_with("Snapshots for ") && !line.ends_with(':')
        })
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn parses_tmutil_output_with_snapshots() {
        let sample = "\
Snapshots for volume group containing disk /:
com.apple.TimeMachine.2026-12-06-100000.local
com.apple.os.update-1234ABCD
";
        assert_eq!(
            parse_tmutil_snapshots(sample),
            vec![
                "com.apple.TimeMachine.2026-12-06-100000.local",
                "com.apple.os.update-1234ABCD",
            ]
        );
    }

    #[test]
    fn parses_tmutil_output_without_snapshots() {
        let sample = "Snapshots for volume group containing disk /:\n";
        assert!(parse_tmutil_snapshots(sample).is_empty());
        assert!(parse_tmutil_snapshots("").is_empty());
    }

    #[test]
    fn probe_tcc_paths_skips_symlinks_and_missing_dirs() {
        let dir = std::env::temp_dir().join(format!(
            "kitx9-sweep-macos-doctor-test-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let real_dir = dir.join("real");
        fs::create_dir(&real_dir).unwrap();
        let link = dir.join("link");
        symlink(&real_dir, &link).unwrap();

        // Only a symlink -> must not follow it, returns Unknown.
        assert_eq!(
            probe_tcc_paths(std::slice::from_ref(&link)),
            FullDiskAccessStatus::Unknown
        );

        // Missing path + real readable directory -> Granted.
        assert_eq!(
            probe_tcc_paths(&[dir.join("missing"), real_dir]),
            FullDiskAccessStatus::Granted
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
