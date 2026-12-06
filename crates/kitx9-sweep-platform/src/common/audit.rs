use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kitx9_sweep_core::audit::AuditRecord;
use kitx9_sweep_engine::ports::{AuditLog, PortError, PortResult};

use crate::native;

/// `audit.jsonl` in the state directory: one JSON record per line, appended
/// and synced before `append` returns. A failed write is an error, so the
/// engine never acts without a durable record.
#[derive(Debug)]
pub struct JsonlAuditLog {
    path: PathBuf,
    lock: Mutex<()>,
}

impl JsonlAuditLog {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            lock: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl AuditLog for JsonlAuditLog {
    fn append(&self, record: &AuditRecord) -> PortResult<()> {
        let mut line = serde_json::to_string(record)
            .map_err(|e| PortError::Io(format!("audit record: {e}")))?;
        line.push('\n');
        let _guard = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(dir) = self.path.parent() {
            native::fs::create_private_dir(dir)?;
        }
        // Links are refused and new files are private (0600 on Unix); see the
        // OS `open_private_append`.
        let mut file = native::fs::open_private_append(&self.path)?;
        // One write call per record keeps lines whole across processes.
        let io = |e: std::io::Error| PortError::Io(format!("{}: {e}", self.path.display()));
        file.write_all(line.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_core::audit::AuditEvent;
    use kitx9_sweep_core::{RunId, Timestamp};

    fn record(n: i64) -> AuditRecord {
        AuditRecord {
            at: Timestamp(n),
            event: AuditEvent::RunFinished {
                run_id: RunId(format!("run-{n}")),
            },
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kitx9-audit-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn appends_one_json_line_per_record() {
        let dir = scratch("append");
        let log = JsonlAuditLog::new(dir.join("state").join("audit.jsonl"));
        log.append(&record(1)).unwrap();
        log.append(&record(2)).unwrap();
        let text = std::fs::read_to_string(log.path()).unwrap();
        let back: Vec<AuditRecord> = text
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(back, [record(1), record(2)]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_failed_write_is_an_error() {
        let dir = scratch("fail");
        std::fs::create_dir_all(&dir).unwrap();
        // A directory where the file should be.
        let log = JsonlAuditLog::new(dir.clone());
        assert!(matches!(log.append(&record(1)), Err(PortError::Io(_))));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_symlinked_audit_file_is_refused_and_its_target_untouched() {
        let dir = scratch("link");
        let state = dir.join("state");
        std::fs::create_dir_all(&state).unwrap();
        let target = dir.join("elsewhere.txt");
        std::fs::write(&target, "keep me\n").unwrap();
        let link = state.join("audit.jsonl");
        if !make_link(&target, &link) {
            // Windows without symlink privilege: nothing to test here.
            let _ = std::fs::remove_dir_all(dir);
            return;
        }
        let log = JsonlAuditLog::new(link);
        assert!(matches!(log.append(&record(1)), Err(PortError::IsLink(_))));
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep me\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn new_state_directory_and_audit_file_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("modes");
        let state = dir.join("state");
        let log = JsonlAuditLog::new(state.join("audit.jsonl"));
        log.append(&record(1)).unwrap();
        let dir_mode = std::fs::metadata(&state).unwrap().permissions().mode();
        let file_mode = std::fs::metadata(log.path()).unwrap().permissions().mode();
        assert_eq!(dir_mode & 0o777, 0o700);
        assert_eq!(file_mode & 0o777, 0o600);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Makes `link` a symlink to `target`. Returns false where the OS
    /// refuses to create one (Windows without developer mode or privilege).
    fn make_link(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file(target, link).is_ok()
        }
    }
}
