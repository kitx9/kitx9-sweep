//! Use cases, one file each. Every use case is a method on
//! [`crate::Engine`]; in M0 they are stubs returning
//! [`crate::EngineError::NotImplemented`].

pub mod apply;
pub mod approve;
pub mod guard;
pub mod plan;
pub mod policy;
pub mod purge;
pub mod runs;
pub mod scan;
pub mod status;
pub mod undo;
