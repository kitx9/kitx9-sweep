use std::path::{Path, PathBuf};
use std::sync::Mutex;

use kitx9_sweep_core::HeldBy;

use crate::ports::{PortResult, ProcessInfo, ProcessProbe};

/// Processes and the directories they hold, set by the test.
#[derive(Debug, Default)]
pub struct FakeProcessProbe {
    inner: Mutex<ProbeInner>,
}

#[derive(Debug, Default)]
struct ProbeInner {
    held: Vec<(PathBuf, HeldBy)>,
    live: Vec<ProcessInfo>,
}

impl FakeProcessProbe {
    /// Marks `path` (and everything under it) as held by `pid`/`name`, and
    /// registers the process as live.
    pub fn hold(&self, path: impl AsRef<Path>, pid: u32, name: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.held.push((
            path.as_ref().to_owned(),
            HeldBy {
                pid,
                name: name.to_owned(),
            },
        ));
        inner.live.push(ProcessInfo {
            pid,
            name: name.to_owned(),
        });
    }

    pub fn add_process(&self, pid: u32, name: &str) {
        self.inner.lock().unwrap().live.push(ProcessInfo {
            pid,
            name: name.to_owned(),
        });
    }
}

impl ProcessProbe for FakeProcessProbe {
    fn holders(&self, path: &Path) -> PortResult<Vec<HeldBy>> {
        let inner = self.inner.lock().unwrap();
        // A process holding anything at or below `path` holds `path`.
        Ok(inner
            .held
            .iter()
            .filter(|(p, _)| p.starts_with(path))
            .map(|(_, h)| h.clone())
            .collect())
    }

    fn live_processes(&self) -> PortResult<Vec<ProcessInfo>> {
        Ok(self.inner.lock().unwrap().live.clone())
    }
}
