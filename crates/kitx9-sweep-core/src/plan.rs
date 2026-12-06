//! Plans: an immutable list of actions identified by a content hash.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Bytes, Item, Os, Timestamp, canonical, schema_tag};

/// Default plan lifetime.
pub const DEFAULT_PLAN_TTL_HOURS: i64 = 24;

/// blake3 of the plan's canonical JSON (with `plan_hash` removed), as 64
/// lowercase hex characters.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct PlanHash(pub String);

impl PlanHash {
    /// Hashes any serializable plan-like value: serializes it, removes a
    /// top-level `plan_hash` field if present, canonicalizes and hashes.
    pub fn of<T: Serialize>(value: &T) -> Result<Self, serde_json::Error> {
        let mut v = serde_json::to_value(value)?;
        if let serde_json::Value::Object(map) = &mut v {
            map.remove("plan_hash");
        }
        let canonical = canonical::to_canonical_string(&v);
        Ok(Self(
            blake3::hash(canonical.as_bytes()).to_hex().to_string(),
        ))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The 4-character confirmation code a human retypes to approve: the first
    /// four hex characters, uppercased.
    pub fn confirmation_code(&self) -> String {
        self.0
            .chars()
            .take(4)
            .collect::<String>()
            .to_ascii_uppercase()
    }
}

impl std::fmt::Display for PlanHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What applying a plan item does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PlanAction {
    /// Move the path to the OS trash. Undoable until purged.
    Trash,
    /// Run the owning tool's own cleanup command. Not undoable.
    NativeCommand { program: String, args: Vec<String> },
}

impl PlanAction {
    pub const fn undoable(&self) -> bool {
        matches!(self, PlanAction::Trash)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PlanItem {
    pub item: Item,
    pub action: PlanAction,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Totals {
    #[serde(flatten)]
    pub bytes: Bytes,
    pub items: u64,
}

impl Totals {
    pub fn of<'a>(items: impl IntoIterator<Item = &'a Item>) -> Self {
        let mut t = Totals::default();
        for item in items {
            t.bytes = t.bytes.add(item.bytes);
            t.items += 1;
        }
        t
    }
}

/// An immutable plan. Create with [`Plan::new`]; the hash covers every other
/// field, so any edit makes [`Plan::verify_hash`] fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Plan {
    pub schema: String,
    pub plan_hash: PlanHash,
    pub os: Os,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub items: Vec<PlanItem>,
    pub totals: Totals,
}

impl Plan {
    pub fn new(os: Os, created_at: Timestamp, items: Vec<PlanItem>) -> Self {
        let totals = Totals::of(items.iter().map(|p| &p.item));
        let mut plan = Plan {
            schema: schema_tag("plan"),
            plan_hash: PlanHash(String::new()),
            os,
            created_at,
            expires_at: created_at.plus_hours(DEFAULT_PLAN_TTL_HOURS),
            items,
            totals,
        };
        plan.plan_hash = plan.compute_hash();
        plan
    }

    pub fn compute_hash(&self) -> PlanHash {
        // Serializing plain data types cannot fail.
        PlanHash::of(self).expect("plan serializes to JSON")
    }

    pub fn verify_hash(&self) -> bool {
        self.compute_hash() == self.plan_hash
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        now >= self.expires_at
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Category, ItemId, Risk, RuleId};

    fn item(path: &str, logical: u64) -> Item {
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: logical,
                bytes_reclaimable: logical / 2,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            identity: None,
            selected: true,
        }
    }

    fn sample() -> Plan {
        Plan::new(
            Os::Macos,
            Timestamp::from_unix_ms(1_796_000_000_000),
            vec![
                PlanItem {
                    item: item("/Users/me/Library/Caches/go-build", 4096),
                    action: PlanAction::Trash,
                },
                PlanItem {
                    item: item("/Users/me/Library/pnpm/store", 8192),
                    action: PlanAction::NativeCommand {
                        program: "pnpm".into(),
                        args: vec!["store".into(), "prune".into()],
                    },
                },
            ],
        )
    }

    #[test]
    fn hash_is_stable_across_constructions() {
        assert_eq!(sample().plan_hash, sample().plan_hash);
        assert_eq!(sample().plan_hash.as_str().len(), 64);
    }

    /// Golden value: if this changes, the canonical form or a plan field
    /// changed, which invalidates every stored approval. Bump the schema
    /// version and record it before updating this constant.
    #[test]
    fn hash_matches_golden_value() {
        assert_eq!(sample().plan_hash.as_str(), GOLDEN_HASH);
    }

    const GOLDEN_HASH: &str = "ed65e0dd025385f5f65e6bd0994b7bdd01ba3a5a5367c5f86c2a82237d194988";

    #[test]
    fn hash_ignores_key_order_and_whitespace() {
        let plan = sample();
        let json = serde_json::to_string_pretty(&plan).unwrap();
        // Re-parse into a Value, reverse key order, hash the Value directly.
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let reversed: serde_json::Map<String, serde_json::Value> =
            v.as_object().unwrap().clone().into_iter().rev().collect();
        assert_eq!(PlanHash::of(&reversed).unwrap(), plan.plan_hash);
        let round: Plan = serde_json::from_str(&json).unwrap();
        assert!(round.verify_hash());
    }

    #[test]
    fn hash_excludes_itself_and_detects_edits() {
        let mut plan = sample();
        plan.plan_hash = PlanHash("0".repeat(64));
        assert_eq!(plan.compute_hash(), sample().plan_hash);

        let mut edited = sample();
        edited.items[0].item.bytes.bytes_logical += 1;
        assert!(!edited.verify_hash());

        let mut reordered = sample();
        reordered.items.reverse();
        assert!(!reordered.verify_hash(), "item order is part of the plan");
    }

    #[test]
    fn confirmation_code_and_expiry() {
        let plan = sample();
        let code = plan.plan_hash.confirmation_code();
        assert_eq!(code.len(), 4);
        assert_eq!(code, plan.plan_hash.as_str()[..4].to_ascii_uppercase());
        assert!(!plan.is_expired(plan.created_at));
        assert!(plan.is_expired(plan.created_at.plus_hours(DEFAULT_PLAN_TTL_HOURS)));
        assert!(!plan.items[1].action.undoable());
    }
}
