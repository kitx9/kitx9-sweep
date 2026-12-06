use super::PortResult;

/// What to schedule: `kitx9-sweep policy run` at a fixed interval.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScheduleSpec {
    /// Absolute path of the `kitx9-sweep` binary to run.
    pub program: String,
    pub args: Vec<String>,
    pub interval_hours: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScheduleStatus {
    NotInstalled,
    Installed(ScheduleSpec),
}

/// The OS scheduler: LaunchAgent on macOS, Task Scheduler on Windows,
/// systemd user timer on Linux. Per-user only; never needs admin/root.
pub trait Scheduler: Send + Sync {
    fn install(&self, spec: &ScheduleSpec) -> PortResult<()>;
    fn uninstall(&self) -> PortResult<()>;
    fn status(&self) -> PortResult<ScheduleStatus>;
}
