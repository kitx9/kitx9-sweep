use kitx9_sweep_core::Timestamp;

/// Wall-clock time. Use cases read time only through this port so tests
/// can pin it.
pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}
