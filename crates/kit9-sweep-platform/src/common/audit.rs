use std::path::{Path, PathBuf};

use kit9_sweep_core::audit::AuditRecord;
use kit9_sweep_engine::ports::{AuditLog, PortError, PortResult};

/// `audit.jsonl` in the state directory: one JSON record per line, appended
/// and synced before `append` returns. Implemented in M2.
#[derive(Debug)]
pub struct JsonlAuditLog {
    path: PathBuf,
}

impl JsonlAuditLog {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl AuditLog for JsonlAuditLog {
    fn append(&self, _record: &AuditRecord) -> PortResult<()> {
        Err(PortError::NotImplemented("JsonlAuditLog::append"))
    }
}
