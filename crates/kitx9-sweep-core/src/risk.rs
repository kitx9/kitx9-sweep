//! Risk levels. The ordering is meaningful: a higher risk is "more costly to
//! lose", so `Risk::Regenerable < Risk::Redownload < Risk::UserData <
//! Risk::Protected`.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    /// Rebuilt automatically by the owning tool (build caches, web caches).
    Regenerable,
    /// Recovered by downloading again (package stores, browser binaries,
    /// simulator runtimes). Plans show the cost.
    Redownload,
    /// Only the user can decide (large and old files, downloads). Listed but
    /// never selected automatically.
    UserData,
    /// Never part of a plan, even when explicitly requested.
    Protected,
}

impl Risk {
    pub const ALL: [Risk; 4] = [
        Risk::Regenerable,
        Risk::Redownload,
        Risk::UserData,
        Risk::Protected,
    ];

    /// Stable code used in JSON and in message keys.
    pub const fn code(self) -> &'static str {
        match self {
            Risk::Regenerable => "regenerable",
            Risk::Redownload => "redownload",
            Risk::UserData => "user_data",
            Risk::Protected => "protected",
        }
    }

    /// Message key for the human-readable label.
    pub fn label_key(self) -> String {
        format!("risk.{}", self.code())
    }

    /// Whether an item of this risk may appear in a plan at all.
    pub const fn plannable(self) -> bool {
        !matches!(self, Risk::Protected)
    }

    /// Whether an item of this risk may be selected without a human picking it.
    pub const fn auto_selectable(self) -> bool {
        matches!(self, Risk::Regenerable | Risk::Redownload)
    }

    /// Whether an approved policy may act on this risk unattended.
    pub const fn policy_allowed(self, allow_redownload: bool) -> bool {
        match self {
            Risk::Regenerable => true,
            Risk::Redownload => allow_redownload,
            Risk::UserData | Risk::Protected => false,
        }
    }
}

impl std::str::FromStr for Risk {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Risk::ALL
            .into_iter()
            .find(|r| r.code() == s)
            .ok_or_else(|| format!("unknown risk `{s}`"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordering_is_by_cost_of_loss() {
        assert!(Risk::Regenerable < Risk::Redownload);
        assert!(Risk::Redownload < Risk::UserData);
        assert!(Risk::UserData < Risk::Protected);
        let mut v = vec![
            Risk::Protected,
            Risk::Regenerable,
            Risk::UserData,
            Risk::Redownload,
        ];
        v.sort();
        assert_eq!(v, Risk::ALL.to_vec());
        assert_eq!(Risk::ALL.iter().max(), Some(&Risk::Protected));
    }

    #[test]
    fn serde_codes_are_stable() {
        for r in Risk::ALL {
            let json = serde_json::to_string(&r).unwrap();
            assert_eq!(json, format!("\"{}\"", r.code()));
            assert_eq!(serde_json::from_str::<Risk>(&json).unwrap(), r);
            assert_eq!(r.code().parse::<Risk>().unwrap(), r);
        }
    }

    #[test]
    fn policy_and_plan_gates() {
        assert!(!Risk::Protected.plannable());
        assert!(Risk::UserData.plannable());
        assert!(!Risk::UserData.auto_selectable());
        assert!(Risk::Regenerable.policy_allowed(false));
        assert!(!Risk::Redownload.policy_allowed(false));
        assert!(Risk::Redownload.policy_allowed(true));
        assert!(!Risk::UserData.policy_allowed(true));
        assert!(!Risk::Protected.policy_allowed(true));
    }
}
