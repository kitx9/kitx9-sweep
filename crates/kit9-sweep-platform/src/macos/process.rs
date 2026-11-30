use std::path::Path;

use kit9_sweep_core::HeldBy;
use kit9_sweep_engine::ports::{PortError, PortResult, ProcessInfo, ProcessProbe};

/// Held-file detection with `libproc` (open files and working directories).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeProcessProbe;

impl ProcessProbe for NativeProcessProbe {
    fn holders(&self, _path: &Path) -> PortResult<Vec<HeldBy>> {
        Err(PortError::NotImplemented("macos ProcessProbe::holders"))
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        Err(PortError::NotImplemented(
            "macos ProcessProbe::live_processes",
        ))
    }
}
