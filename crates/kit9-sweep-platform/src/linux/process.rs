use std::path::Path;

use kit9_sweep_core::HeldBy;
use kit9_sweep_engine::ports::{PortError, PortResult, ProcessInfo, ProcessProbe};

/// Held-file detection by scanning `/proc/*/fd` and `/proc/*/cwd`.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeProcessProbe;

impl ProcessProbe for NativeProcessProbe {
    fn holders(&self, _path: &Path) -> PortResult<Vec<HeldBy>> {
        Err(PortError::NotImplemented("linux ProcessProbe::holders"))
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        Err(PortError::NotImplemented(
            "linux ProcessProbe::live_processes",
        ))
    }
}
