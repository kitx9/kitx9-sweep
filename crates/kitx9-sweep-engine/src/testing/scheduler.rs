use std::sync::Mutex;

use crate::ports::{PortResult, ScheduleSpec, ScheduleStatus, Scheduler};

#[derive(Debug, Default)]
pub struct FakeScheduler {
    installed: Mutex<Option<ScheduleSpec>>,
}

impl Scheduler for FakeScheduler {
    fn install(&self, spec: &ScheduleSpec) -> PortResult<()> {
        *self.installed.lock().unwrap() = Some(spec.clone());
        Ok(())
    }

    fn uninstall(&self) -> PortResult<()> {
        *self.installed.lock().unwrap() = None;
        Ok(())
    }

    fn status(&self) -> PortResult<ScheduleStatus> {
        Ok(match self.installed.lock().unwrap().clone() {
            Some(spec) => ScheduleStatus::Installed(spec),
            None => ScheduleStatus::NotInstalled,
        })
    }
}
