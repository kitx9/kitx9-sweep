//! JSON schema export. Later milestones write these to
//! `docs/reference/schemas/` and compare them against the last release.

use schemars::{Schema, schema_for};

use crate::output::{DoctorView, ErrorView, ExplainView, ItemView, PlanView, ScanView, StatusView};
use crate::{ApplyReport, Approval, Plan, Run, ScanRecord, audit::AuditRecord};

/// Every top-level JSON document, keyed by its schema kind.
pub fn all() -> Vec<(&'static str, Schema)> {
    vec![
        ("error", schema_for!(ErrorView)),
        ("item", schema_for!(ItemView)),
        ("scan", schema_for!(ScanView)),
        ("plan", schema_for!(Plan)),
        ("approval", schema_for!(Approval)),
        ("run", schema_for!(Run)),
        ("apply", schema_for!(ApplyReport)),
        ("audit", schema_for!(AuditRecord)),
        ("doctor", schema_for!(DoctorView)),
        ("plan-view", schema_for!(PlanView)),
        ("explain", schema_for!(ExplainView)),
        ("scan-record", schema_for!(ScanRecord)),
        ("status", schema_for!(StatusView)),
    ]
}

#[cfg(test)]
mod tests {
    #[test]
    fn schemas_generate() {
        let all = super::all();
        assert_eq!(all.len(), 13);
        for (name, schema) in all {
            let json = serde_json::to_value(&schema).unwrap();
            assert!(json.is_object(), "{name}");
        }
    }
}
