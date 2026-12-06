//! Port traits: the engine's only way to touch the outside world.
//!
//! One file per port. Adapters live in `kitx9-sweep-platform` (one file per
//! port per OS) and fakes in [`crate::testing`]. All ports are `Send + Sync`
//! so one engine can serve the CLI, MCP and desktop app.

mod approver;
mod audit;
mod clock;
mod fs;
mod host;
mod process;
mod scheduler;
mod state;
mod tool;
mod trash;

pub use approver::{ApprovalDecision, Approver, PolicyDecision};
pub use audit::AuditLog;
pub use clock::Clock;
pub use fs::{DirEntry, EntryKind, FileSystem, FsMeta};
pub use host::{FullDiskAccessStatus, HostProbe, LocalSnapshotsStatus, StateDirProbe};
pub use process::{ProcessInfo, ProcessProbe};
pub use scheduler::{ScheduleSpec, ScheduleStatus, Scheduler};
pub use state::{PlanLock, StateStore};
pub use tool::{ToolInvocation, ToolOutput, ToolRunner};
pub use trash::Trash;

/// Errors any port can return. Paths are carried as display strings.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PortError {
    #[error("not found: {0}")]
    NotFound(String),
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    /// The operation does not exist on this OS (e.g. biometric approval on Linux).
    #[error("unsupported on this platform: {0}")]
    Unsupported(&'static str),
    /// The adapter is a stub awaiting a later milestone.
    #[error("adapter not implemented yet: {0}")]
    NotImplemented(&'static str),
    /// The path is a symlink, junction or reparse point and was not followed.
    #[error("refusing to follow link: {0}")]
    IsLink(String),
    /// Another holder has the lock (see [`StateStore::lock_plan`]).
    #[error("locked by another process: {0}")]
    Locked(String),
    #[error("i/o error: {0}")]
    Io(String),
}

pub type PortResult<T> = Result<T, PortError>;
