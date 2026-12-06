//! Use cases and port traits for kitx9-sweep.
//!
//! The engine holds all logic shared by every surface (CLI, agent subset,
//! MCP, TUI, desktop app). It reaches the outside world only through the
//! port traits in [`ports`]; `kitx9-sweep-platform` provides the real
//! adapters and [`testing`] (feature `testing`) provides in-memory fakes.
//! The engine never inspects the host OS.

pub mod config;
pub mod engine;
pub mod error;
pub mod ports;
pub mod usecases;

#[cfg(any(test, feature = "testing"))]
pub mod testing;

pub use config::Config;
pub use engine::{Engine, Ports};
pub use error::EngineError;
pub use ports::PortError;
pub use usecases::guard::{Guard, GuardVerdict};
