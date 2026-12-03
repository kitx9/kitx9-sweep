use std::sync::Mutex;

use crate::ports::{PortError, PortResult, ToolInvocation, ToolOutput, ToolRunner};

/// Scripted tool runner: register outputs per (program, args) and inspect
/// the calls made. Unregistered calls fail with `NotFound` (tool missing).
#[derive(Debug, Default)]
pub struct FakeToolRunner {
    inner: Mutex<ToolInner>,
}

/// A scripted response: program, args, output.
type Response = (String, Vec<String>, ToolOutput);

#[derive(Debug, Default)]
struct ToolInner {
    responses: Vec<Response>,
    calls: Vec<ToolInvocation>,
    failures: Vec<(String, Vec<String>, PortError)>,
}

impl FakeToolRunner {
    pub fn respond(&self, program: &str, args: &[&str], exit_status: i32, stdout: &str) {
        self.inner.lock().unwrap().responses.push((
            program.to_owned(),
            args.iter().map(|s| (*s).to_owned()).collect(),
            ToolOutput {
                exit_status,
                stdout: stdout.to_owned(),
                stderr: String::new(),
            },
        ));
    }

    /// Scripts a port error (for example a timeout) for one call.
    pub fn fail(&self, program: &str, args: &[&str], error: PortError) {
        self.inner.lock().unwrap().failures.push((
            program.to_owned(),
            args.iter().map(|s| (*s).to_owned()).collect(),
            error,
        ));
    }

    pub fn calls(&self) -> Vec<ToolInvocation> {
        self.inner.lock().unwrap().calls.clone()
    }
}

impl ToolRunner for FakeToolRunner {
    fn run(&self, invocation: &ToolInvocation) -> PortResult<ToolOutput> {
        let mut inner = self.inner.lock().unwrap();
        inner.calls.push(invocation.clone());
        if let Some((_, _, e)) = inner
            .failures
            .iter()
            .find(|(p, a, _)| *p == invocation.program && *a == invocation.args)
        {
            return Err(e.clone());
        }
        inner
            .responses
            .iter()
            .find(|(p, a, _)| *p == invocation.program && *a == invocation.args)
            .map(|(_, _, o)| o.clone())
            .ok_or_else(|| PortError::NotFound(invocation.program.clone()))
    }
}
