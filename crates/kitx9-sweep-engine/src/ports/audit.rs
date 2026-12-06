use kitx9_sweep_core::audit::AuditRecord;

use super::PortResult;

/// Append-only audit log (`audit.jsonl` in the state directory).
///
/// # Contract
///
/// `append` returns only after the record is durable (flushed and synced).
/// The engine writes a record **before** each destructive step and stops if
/// `append` fails.
pub trait AuditLog: Send + Sync {
    fn append(&self, record: &AuditRecord) -> PortResult<()>;
}
