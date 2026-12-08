//! Rule identifiers. Rule definitions live in `kitx9-sweep-rules`; core only
//! knows the id so items and plans can reference the rule that matched.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A rule id: `<group>.<name>`, lowercase ASCII letters, digits and `-`,
/// for example `node.pnpm-store`.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(try_from = "String", into = "String")]
#[schemars(with = "String")]
pub struct RuleId(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("invalid rule id `{0}`: expected `<group>.<name>` of [a-z0-9-]")]
pub struct InvalidRuleId(pub String);

impl RuleId {
    pub fn new(s: impl Into<String>) -> Result<Self, InvalidRuleId> {
        let s = s.into();
        let valid_part = |p: &str| {
            !p.is_empty()
                && p.bytes()
                    .all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'-'))
        };
        match s.split_once('.') {
            Some((group, name)) if valid_part(group) && valid_part(name) => Ok(Self(s)),
            _ => Err(InvalidRuleId(s)),
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Message key of the short end-user title, `rule.<id>.title`.
    pub fn title_key(&self) -> String {
        format!("rule.{}.title", self.0)
    }

    /// Message key of the one-line consequence of cleaning it,
    /// `rule.<id>.consequence`.
    pub fn consequence_key(&self) -> String {
        format!("rule.{}.consequence", self.0)
    }
}

impl TryFrom<String> for RuleId {
    type Error = InvalidRuleId;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::new(s)
    }
}

impl From<RuleId> for String {
    fn from(r: RuleId) -> Self {
        r.0
    }
}

impl std::fmt::Display for RuleId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_format() {
        assert!(RuleId::new("node.pnpm-store").is_ok());
        assert!(RuleId::new("go.build-cache").is_ok());
        for bad in ["node", ".x", "x.", "Node.x", "a.b c", "a_b.c"] {
            assert!(RuleId::new(bad).is_err(), "{bad}");
        }
        assert!(serde_json::from_str::<RuleId>("\"bad\"").is_err());
    }
}
