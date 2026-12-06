use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kitx9_sweep_core::audit::AuditRecord;
use kitx9_sweep_engine::ports::{AuditLog, PortError, PortResult};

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
        let io = |e: std::io::Error| PortError::Io(format!("{}: {e}", self.path.display()));
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .map_err(io)?;
        // One write call per record keeps lines whole across processes.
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
}
