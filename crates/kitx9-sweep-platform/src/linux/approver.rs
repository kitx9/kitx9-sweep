use kitx9_sweep_engine::ports::Approver;

/// Linux has no system biometric approval; approval uses the TTY, TUI or GUI.
pub fn biometric() -> Option<Box<dyn Approver>> {
    None
}
