//! JSON schema export. Later milestones write these to
//! `docs/reference/schemas/` and compare them against the last release.

use schemars::{Schema, schema_for};

use crate::output::{
    CleanResultView, DiskSpaceView, DoctorView, ErrorView, ExplainView, ItemView, OverviewView,
    PlanView, PolicyView, PurgeReportView, RunDetailView, RunsView, ScanProgress, ScanView,
    StatusView, UndoReportView,
};
use crate::{
    ApplyReport, Approval, PendingApproval, Plan, Policy, Run, ScanRecord, UserSettings,
    audit::AuditRecord,
};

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
        ("pending", schema_for!(PendingApproval)),
        ("runs", schema_for!(RunsView)),
        ("run-detail", schema_for!(RunDetailView)),
        ("undo", schema_for!(UndoReportView)),
        ("purge", schema_for!(PurgeReportView)),
        ("overview", schema_for!(OverviewView)),
        ("policy", schema_for!(Policy)),
        ("policy-status", schema_for!(PolicyView)),
        ("settings", schema_for!(UserSettings)),
        // Desktop app only: the consumer flow (ADR 0011).
        ("scan-progress", schema_for!(ScanProgress)),
        ("disk-space", schema_for!(DiskSpaceView)),
        ("clean-result", schema_for!(CleanResultView)),
    ]
}

#[cfg(test)]
mod tests {
    /// Collects every enum value, constant and property name in a schema.
    fn names(value: &serde_json::Value, out: &mut Vec<String>) {
        match value {
            serde_json::Value::Object(map) => {
                for (key, v) in map {
                    match key.as_str() {
                        "properties" => {
                            if let Some(props) = v.as_object() {
                                out.extend(props.keys().cloned());
                            }
                        }
                        "const" => out.extend(v.as_str().map(str::to_owned)),
                        "enum" => {
                            out.extend(
                                v.as_array()
                                    .into_iter()
                                    .flatten()
                                    .filter_map(|e| e.as_str().map(str::to_owned)),
                            );
                        }
                        _ => {}
                    }
                    names(v, out);
                }
            }
            serde_json::Value::Array(items) => items.iter().for_each(|v| names(v, out)),
            _ => {}
        }
    }

    /// The one casing rule: every field name, code and enum value in JSON is
    /// snake_case (see docs/development/conventions.md).
    #[test]
    fn json_names_and_values_are_snake_case() {
        for (kind, schema) in super::all() {
            let json = serde_json::to_value(&schema).unwrap();
            let mut found = Vec::new();
            names(&json, &mut found);
            for name in found {
                // `schema` tags (`kitx9-sweep/run@3`) are not enum values.
                if name.starts_with("kitx9-sweep/") {
                    continue;
                }
                assert!(
                    !name.contains('-') && name == name.to_lowercase(),
                    "{kind}: `{name}` is not snake_case"
                );
            }
        }
    }

    #[test]
    fn every_document_has_a_registered_schema() {
        let kinds: Vec<&str> = super::all().into_iter().map(|(k, _)| k).collect();
        for kind in [
            "pending",
            "runs",
            "run-detail",
            "undo",
            "purge",
            "plan-view",
            "policy",
            "policy-status",
            "settings",
        ] {
            assert!(kinds.contains(&kind), "{kind} is not registered");
        }
    }

    #[test]
    fn schemas_generate() {
        let all = super::all();
        assert_eq!(all.len(), 25);
        for (name, schema) in all {
            let json = serde_json::to_value(&schema).unwrap();
            assert!(json.is_object(), "{name}");
        }
    }
}
