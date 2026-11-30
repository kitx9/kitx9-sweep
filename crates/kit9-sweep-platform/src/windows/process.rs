use std::path::Path;

use kit9_sweep_core::HeldBy;
use kit9_sweep_engine::ports::{PortError, PortResult, ProcessInfo, ProcessProbe};

/// Held-file detection with the Restart Manager (`RmGetList`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeProcessProbe;

impl ProcessProbe for NativeProcessProbe {
    fn holders(&self, _path: &Path) -> PortResult<Vec<HeldBy>> {
        Err(PortError::NotImplemented("windows ProcessProbe::holders"))
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        Err(PortError::NotImplemented(
            "windows ProcessProbe::live_processes",
        ))
    }
}
