//! Windows adapters.

use kitx9_sweep_core::Os;

pub mod approver;
pub mod doctor;
pub mod fs;
pub mod paths;
pub mod process;
pub mod scheduler;
pub mod trash;

pub const OS: Os = Os::Windows;
