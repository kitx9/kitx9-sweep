//! `plan`: turn scan items into an immutable, hashed plan.

use kit9_sweep_core::{Item, Plan, Risk};

use crate::{Engine, EngineError};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlanRequest {
    /// `--free`: pick the cheapest items until this many bytes are reclaimable.
    pub free_bytes: Option<u64>,
    /// Risks to include; empty means the defaults (`regenerable`, `redownload`).
    pub risks: Vec<Risk>,
    pub min_size: Option<u64>,
    pub older_than_days: Option<u32>,
}

impl Engine {
    /// Builds a plan from `items` and saves it to the state store. Protected
    /// items are rejected even if present in the input.
    pub fn plan(&self, items: &[Item], request: &PlanRequest) -> Result<Plan, EngineError> {
        let _ = (items, request);
        Err(EngineError::NotImplemented("plan"))
    }
}
