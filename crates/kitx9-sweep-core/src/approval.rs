//! Approval records: who approved which plan hash, and until when.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{PlanHash, Timestamp, schema_tag};

/// The channel that produced an approval. Serialized as a string:
/// `tty`, `tui`, `gui` or `policy:<policy_hash>`.
///
/// Agent surfaces (`kitx9-sweep agent …`, MCP) have no variant on purpose:
/// they cannot approve.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub enum ApprovedBy {
    Tty,
    Tui,
    Gui,
    Policy { policy_hash: String },
}

impl From<ApprovedBy> for String {
    fn from(by: ApprovedBy) -> Self {
        match by {
            ApprovedBy::Tty => "tty".into(),
            ApprovedBy::Tui => "tui".into(),
            ApprovedBy::Gui => "gui".into(),
            ApprovedBy::Policy { policy_hash } => format!("policy:{policy_hash}"),
        }
    }
}

impl TryFrom<String> for ApprovedBy {
    type Error = String;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        match s.as_str() {
            "tty" => Ok(Self::Tty),
            "tui" => Ok(Self::Tui),
            "gui" => Ok(Self::Gui),
            other => match other.strip_prefix("policy:") {
                Some(h) if !h.is_empty() => Ok(Self::Policy {
                    policy_hash: h.to_owned(),
                }),
                _ => Err(format!("unknown approval channel `{s}`")),
            },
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
}

impl Approval {
    pub fn new(plan_hash: PlanHash, by: ApprovedBy, at: Timestamp, expires_at: Timestamp) -> Self {
        Self {
            schema: schema_tag("approval"),
            plan_hash,
            by,
            at,
            expires_at,
        }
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
}

impl PendingApproval {
    pub fn new(plan_hash: PlanHash) -> Self {
        Self {
            schema: schema_tag("pending"),
            code: PENDING_APPROVAL_CODE.to_owned(),
            confirmation_code: plan_hash.confirmation_code(),
            how: format!("kitx9-sweep approve {plan_hash}"),
            plan_hash,
        }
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
            ApprovedBy::Policy {
                policy_hash: "ab12".into(),
            },
        ] {
            let json = serde_json::to_string(&by).unwrap();
            assert_eq!(serde_json::from_str::<ApprovedBy>(&json).unwrap(), by);
        }
        assert_eq!(
            serde_json::to_string(&ApprovedBy::Policy {
                policy_hash: "x".into()
            })
            .unwrap(),
            "\"policy:x\""
        );
        assert!(serde_json::from_str::<ApprovedBy>("\"agent\"").is_err());
        assert!(serde_json::from_str::<ApprovedBy>("\"policy:\"").is_err());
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
        assert_eq!(json.as_object().unwrap().len(), 5);
    }
}
