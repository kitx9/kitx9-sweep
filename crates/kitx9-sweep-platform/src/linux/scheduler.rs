use kitx9_sweep_engine::ports::{PortError, PortResult, ScheduleSpec, ScheduleStatus, Scheduler};

/// systemd user timer in `~/.config/systemd/user`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeScheduler;

impl Scheduler for NativeScheduler {
    fn install(&self, _spec: &ScheduleSpec) -> PortResult<()> {
        Err(PortError::NotImplemented("linux Scheduler::install"))
    }

    fn uninstall(&self) -> PortResult<()> {
        Err(PortError::NotImplemented("linux Scheduler::uninstall"))
    }

    fn status(&self) -> PortResult<ScheduleStatus> {
        Err(PortError::NotImplemented("linux Scheduler::status"))
    }
}
