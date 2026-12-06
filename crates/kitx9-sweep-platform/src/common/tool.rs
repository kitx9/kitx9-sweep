use kitx9_sweep_engine::ports::{PortError, PortResult, ToolInvocation, ToolOutput, ToolRunner};

/// Runs tools with `std::process::Command` (never a shell), with a timeout.
/// Implemented in M1/M2.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessToolRunner;

impl ToolRunner for ProcessToolRunner {
    fn run(&self, _invocation: &ToolInvocation) -> PortResult<ToolOutput> {
        Err(PortError::NotImplemented("ProcessToolRunner::run"))
    }
}
