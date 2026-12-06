//! MCP server over stdio. Exposes the agent subset only: `scan`, `plan`,
//! `explain`, `apply`, `status`. There is no approval tool and no tool that
//! changes the auto-approve policy, by design (ADR 0003, ADR 0010).

use kitx9_sweep_engine::Engine;

/// Tool names the server will expose. No tool can approve a plan or change
/// the auto-approve policy.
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
    /// Engine use cases and words no tool name may contain: approving a
    /// plan, and writing the auto-approve policy (widening needs a human
    /// approver; even narrowing belongs to human surfaces).
    const BANNED: &[&str] = &[
        "approve",
        "set_policy",
        "narrow_policy",
        "turn_off_policy",
        "propose_policy",
        "policy_auto",
    ];

    #[test]
    fn exposes_no_approval_or_policy_writing_tool() {
        for tool in super::TOOLS {
            for banned in BANNED {
                assert!(!tool.contains(banned), "{tool} contains {banned}");
            }
        }
    }
}
