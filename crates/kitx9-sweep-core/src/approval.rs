//! Approval records: who approved which plan hash, and until when.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::{PlanHash, PolicyGap, PolicyGapView, Timestamp, schema_tag};

/// The channel that produced an approval: `tty`, `tui`, `gui` or `policy`.
///
/// `policy` means the auto-approve policy covered the plan at apply time
/// (ADR 0010); the run and the audit record carry the policy hash next to
/// it. Agent surfaces (`kitx9-sweep agent …`, MCP) have no variant on
/// purpose: they cannot approve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovedBy {
    Tty,
    Tui,
    Gui,
    Policy,
}

impl ApprovedBy {
    /// The JSON value: `tty`, `tui`, `gui` or `policy`.
    pub const fn code(self) -> &'static str {
        match self {
            ApprovedBy::Tty => "tty",
            ApprovedBy::Tui => "tui",
            ApprovedBy::Gui => "gui",
            ApprovedBy::Policy => "policy",
        }
    }
}

impl From<ApprovedBy> for String {
    fn from(by: ApprovedBy) -> Self {
        by.code().to_owned()
    }
}

/// How the human said yes, when it was not by typing the plan's code.
///
/// `gui_confirm`: the user built the plan in the desktop app and pressed
/// Clean after the in-app confirmation (ADR 0011). Only the desktop app's own
/// clean command records it; a plan made anywhere else still needs the typed
/// code. An approval without a method was given by typing the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMethod {
    GuiConfirm,
}

impl ApprovalMethod {
    /// The JSON value: `gui_confirm`.
    pub const fn code(self) -> &'static str {
        match self {
            ApprovalMethod::GuiConfirm => "gui_confirm",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Approval {
    pub schema: String,
    pub plan_hash: PlanHash,
    pub by: ApprovedBy,
    pub at: Timestamp,
    pub expires_at: Timestamp,
    /// Absent when the human typed the plan's confirmation code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<ApprovalMethod>,
}

impl Approval {
    pub fn new(plan_hash: PlanHash, by: ApprovedBy, at: Timestamp, expires_at: Timestamp) -> Self {
        Self {
            schema: schema_tag("approval"),
            plan_hash,
            by,
            at,
            expires_at,
            method: None,
        }
    }

    /// The same approval, given by `method` instead of a typed code.
    pub fn with_method(mut self, method: ApprovalMethod) -> Self {
        self.method = Some(method);
        self
    }

    /// An approval is valid for exactly one plan hash, until it expires.
    pub fn covers(&self, plan_hash: &PlanHash, now: Timestamp) -> bool {
        &self.plan_hash == plan_hash && now < self.expires_at
    }
}

/// The `code` of every [`PendingApproval`] body, and the [`ErrorCode`] value
/// for the same condition: the one signal for "waiting for a human".
///
/// [`ErrorCode`]: crate::ErrorCode
pub const PENDING_APPROVAL_CODE: &str = "pending_approval";

/// `kitx9-sweep/pending@1`: why a command exits 75. The plan has no valid
/// human approval yet; an agent tells the human to run `how` and retries
/// later. Every surface (CLI, MCP, TUI, desktop) uses this one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PendingApproval {
    pub schema: String,
    /// Always `pending_approval`.
    pub code: String,
    pub plan_hash: PlanHash,
    pub confirmation_code: String,
    /// The command a human runs to approve, e.g. `kitx9-sweep approve <hash>`.
    pub how: String,
    /// Why the auto-approve policy did not cover the plan (ADR 0010), e.g.
    /// `policy_off`, `user_data_item`, `over_max_bytes`.
    #[serde(default)]
    pub policy_gaps: Vec<PolicyGapView>,
}

impl PendingApproval {
    pub fn new(plan_hash: PlanHash) -> Self {
        Self {
            schema: schema_tag("pending"),
            code: PENDING_APPROVAL_CODE.to_owned(),
            confirmation_code: plan_hash.confirmation_code(),
            how: format!("kitx9-sweep approve {plan_hash}"),
            plan_hash,
            policy_gaps: vec![],
        }
    }

    /// The document with the policy gaps rendered in `lang`.
    pub fn with_policy_gaps(mut self, gaps: &[PolicyGap], lang: Lang) -> Self {
        self.policy_gaps = gaps
            .iter()
            .map(|g| PolicyGapView::render(*g, lang))
            .collect();
        self
    }

    /// The same document with the gap texts in `lang`.
    pub fn localized(self, lang: Lang) -> Self {
        let gaps: Vec<PolicyGap> = self.policy_gaps.iter().map(|g| g.code).collect();
        self.with_policy_gaps(&gaps, lang)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approved_by_round_trips_as_string() {
        for by in [
            ApprovedBy::Tty,
            ApprovedBy::Tui,
            ApprovedBy::Gui,
            ApprovedBy::Policy,
        ] {
            let json = serde_json::to_string(&by).unwrap();
            assert_eq!(serde_json::from_str::<ApprovedBy>(&json).unwrap(), by);
        }
        assert_eq!(
            serde_json::to_string(&ApprovedBy::Policy).unwrap(),
            "\"policy\""
        );
        assert!(serde_json::from_str::<ApprovedBy>("\"agent\"").is_err());
        assert!(serde_json::from_str::<ApprovedBy>("\"policy:ab\"").is_err());
    }

    #[test]
    fn the_method_is_written_only_for_in_app_confirmation() {
        let h = PlanHash("a".repeat(64));
        let typed = Approval::new(h.clone(), ApprovedBy::Gui, Timestamp(0), Timestamp(9));
        let json = serde_json::to_value(&typed).unwrap();
        assert!(json.get("method").is_none());
        assert_eq!(json["schema"], "kitx9-sweep/approval@2");

        let confirmed = typed.with_method(ApprovalMethod::GuiConfirm);
        let json = serde_json::to_value(&confirmed).unwrap();
        assert_eq!(json["by"], "gui");
        assert_eq!(json["method"], "gui_confirm");
        assert_eq!(serde_json::from_value::<Approval>(json).unwrap(), confirmed);
        // Records written before the method existed still load.
        let old = serde_json::json!({
            "schema": "kitx9-sweep/approval@1",
            "plan_hash": h.as_str(),
            "by": "tty",
            "at": 0,
            "expires_at": 9,
        });
        assert_eq!(
            serde_json::from_value::<Approval>(old).unwrap().method,
            None
        );
    }

    #[test]
    fn covers_only_its_hash_until_expiry() {
        let h = PlanHash("a".repeat(64));
        let a = Approval::new(h.clone(), ApprovedBy::Tty, Timestamp(0), Timestamp(100));
        assert!(a.covers(&h, Timestamp(99)));
        assert!(!a.covers(&h, Timestamp(100)));
        assert!(!a.covers(&PlanHash("b".repeat(64)), Timestamp(1)));
    }

    #[test]
    fn pending_approval_body() {
        let h = PlanHash(format!("ab12{}", "0".repeat(60)));
        let json = serde_json::to_value(PendingApproval::new(h.clone())).unwrap();
        assert_eq!(json["code"], "pending_approval");
        assert_eq!(json["plan_hash"], h.as_str());
        assert_eq!(json["confirmation_code"], "AB12");
        assert_eq!(json["how"], format!("kitx9-sweep approve {h}"));
        assert_eq!(json["schema"], "kitx9-sweep/pending@1");
        assert_eq!(json["policy_gaps"], serde_json::json!([]));
        assert_eq!(json.as_object().unwrap().len(), 6);

        let doc = PendingApproval::new(h)
            .with_policy_gaps(&[PolicyGap::PolicyOff, PolicyGap::OverMaxBytes], Lang::En);
        let json = serde_json::to_value(&doc).unwrap();
        assert_eq!(json["policy_gaps"][0]["code"], "policy_off");
        assert_eq!(json["policy_gaps"][1]["code"], "over_max_bytes");
        let vi = doc.localized(Lang::Vi);
        assert_eq!(vi.policy_gaps.len(), 2);
        assert_ne!(
            vi.policy_gaps[0].message,
            serde_json::from_value::<PendingApproval>(json)
                .unwrap()
                .policy_gaps[0]
                .message
        );
    }
}
