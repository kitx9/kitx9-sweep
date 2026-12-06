use kitx9_sweep_engine::ports::{PortError, PortResult, ScheduleSpec, ScheduleStatus, Scheduler};

/// Per-user LaunchAgent in `~/Library/LaunchAgents`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeScheduler;

impl Scheduler for NativeScheduler {
    fn install(&self, _spec: &ScheduleSpec) -> PortResult<()> {
        Err(PortError::NotImplemented("macos Scheduler::install"))
    }

    fn uninstall(&self) -> PortResult<()> {
        Err(PortError::NotImplemented("macos Scheduler::uninstall"))
    }

    fn status(&self) -> PortResult<ScheduleStatus> {
        Err(PortError::NotImplemented("macos Scheduler::status"))
    }
}
