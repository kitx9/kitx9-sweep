use super::PortResult;

/// A tool's own cleanup or path-query command (`pnpm store prune`,
/// `go env GOCACHE`, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInvocation {
    /// Program name resolved on `PATH`, never through a shell.
    pub program: String,
    pub args: Vec<String>,
    pub timeout_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub exit_status: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Runs external tools without a shell. Every run is audited by the engine
/// like any other step, and native cleanup commands are never undoable.
pub trait ToolRunner: Send + Sync {
    fn run(&self, invocation: &ToolInvocation) -> PortResult<ToolOutput>;
}
