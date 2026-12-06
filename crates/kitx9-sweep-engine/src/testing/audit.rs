use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use kitx9_sweep_core::audit::AuditRecord;

use crate::ports::{AuditLog, PortError, PortResult};

/// Audit log kept in memory. `set_failing(true)` makes every append fail, to
/// test that use cases refuse to act without an audit trail.
#[derive(Debug, Default)]
pub struct MemoryAuditLog {
    records: Mutex<Vec<AuditRecord>>,
    failing: AtomicBool,
}

impl MemoryAuditLog {
    pub fn set_failing(&self, failing: bool) {
        self.failing.store(failing, Ordering::SeqCst);
    }

    pub fn records(&self) -> Vec<AuditRecord> {
        self.records.lock().unwrap().clone()
    }
}

impl AuditLog for MemoryAuditLog {
    fn append(&self, record: &AuditRecord) -> PortResult<()> {
        if self.failing.load(Ordering::SeqCst) {
            return Err(PortError::Io("injected audit failure".into()));
        }
        self.records.lock().unwrap().push(record.clone());
        Ok(())
    }
}
