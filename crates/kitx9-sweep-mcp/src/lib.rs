//! MCP server over stdio. Exposes the agent subset only: `scan`, `plan`,
//! `explain`, `apply`, `status`. There is no approval tool, by design.
//!
//! M0 is an empty stub; the server lands in M3.

use kitx9_sweep_engine::Engine;

/// Tool names the server will expose. No tool can approve a plan.
pub const TOOLS: &[&str] = &["scan", "plan", "explain", "apply", "status"];

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("the MCP server is not implemented yet")]
    NotImplemented,
}

#[derive(Debug, Clone)]
pub struct McpServer {
    engine: Engine,
}

impl McpServer {
    pub fn new(engine: Engine) -> Self {
        Self { engine }
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Serves MCP on stdin/stdout until the client disconnects.
    pub fn serve_stdio(&self) -> Result<(), McpError> {
        Err(McpError::NotImplemented)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn exposes_no_approval_tool() {
        assert!(!super::TOOLS.iter().any(|t| t.contains("approve")));
    }
}
