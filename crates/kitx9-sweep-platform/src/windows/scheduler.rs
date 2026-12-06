use kitx9_sweep_engine::ports::{PortError, PortResult, ScheduleSpec, ScheduleStatus, Scheduler};

/// Per-user Task Scheduler task; never needs admin.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeScheduler;

impl Scheduler for NativeScheduler {
    fn install(&self, _spec: &ScheduleSpec) -> PortResult<()> {
        Err(PortError::NotImplemented("windows Scheduler::install"))
    }

    fn uninstall(&self) -> PortResult<()> {
        Err(PortError::NotImplemented("windows Scheduler::uninstall"))
    }

    fn status(&self) -> PortResult<ScheduleStatus> {
        Err(PortError::NotImplemented("windows Scheduler::status"))
    }
}
