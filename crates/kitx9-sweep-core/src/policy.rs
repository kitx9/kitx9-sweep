//! The auto-approve policy: `kitx9-sweep/policy@1`.
//!
//! A human turns auto-approve on once; after that `apply` runs a plan that
//! has no approval of its own when the policy covers it. Turning the policy
//! on, or widening it, needs a human to type the policy's confirmation code
//! (the first four hex characters of [`Policy::hash`]); turning it off or
//! narrowing it needs no code. See `docs/adr/0010-auto-approve-policy.md`.
//!
//! This module holds the document and the pure rules over it: whether a
//! change widens the policy, and why a plan is or is not covered. Storing
//! the document and asking the human are the engine's job.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::i18n::{self, Lang};
use crate::{ApprovedBy, Plan, PlanAction, Risk, Timestamp, canonical, schema_tag};

/// The human surface that wrote a policy document. Agents have no variant:
/// they cannot write a policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HumanSurface {
    Tty,
    Tui,
    Gui,
}

impl HumanSurface {
    pub const fn code(self) -> &'static str {
        match self {
            HumanSurface::Tty => "tty",
            HumanSurface::Tui => "tui",
            HumanSurface::Gui => "gui",
        }
    }
}

impl From<HumanSurface> for ApprovedBy {
    fn from(s: HumanSurface) -> Self {
        match s {
            HumanSurface::Tty => ApprovedBy::Tty,
            HumanSurface::Tui => ApprovedBy::Tui,
            HumanSurface::Gui => ApprovedBy::Gui,
        }
    }
}

/// blake3 of a policy document's canonical JSON, as 64 lowercase hex
/// characters. The document has no hash field of its own.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct PolicyHash(pub String);

impl PolicyHash {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The 4-character code a human types to turn on or widen this policy:
    /// the first four hex characters, uppercased (the same rule as plans).
    pub fn confirmation_code(&self) -> String {
        self.0
            .chars()
            .take(4)
            .collect::<String>()
            .to_ascii_uppercase()
    }

    /// Whether `typed` is this policy's confirmation code. Surrounding
    /// whitespace and letter case are ignored, nothing else is.
    pub fn matches_code(&self, typed: &str) -> bool {
        let code = self.confirmation_code();
        code.len() == 4 && typed.trim().eq_ignore_ascii_case(&code)
    }

    /// The first [`crate::display::SHORT_HASH_LEN`] characters, for display.
    pub fn short(&self) -> String {
        crate::display::short_hash(&self.0)
    }
}

impl std::fmt::Display for PolicyHash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// What a human asks the policy to allow. The engine turns settings into a
/// [`Policy`] document stamped with the time and the surface.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PolicySettings {
    pub enabled: bool,
    /// `None`: never expires.
    pub expires_at: Option<Timestamp>,
    pub allow_user_data: bool,
    pub allow_native_commands: bool,
    /// `None`: no size limit per apply.
    pub max_bytes: Option<u64>,
}

/// `kitx9-sweep/policy@1`, stored as `policy.json` in the state directory.
///
/// With no stored document, or one that cannot be read, auto-approve is off.
/// Unknown fields are rejected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema: String,
    pub enabled: bool,
    pub created_at: Timestamp,
    /// The human surface that wrote this document.
    pub approved_by: HumanSurface,
    /// After this instant the policy covers nothing. Absent: no expiry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
    /// Whether items of risk `user_data` may run without a code.
    #[serde(default)]
    pub allow_user_data: bool,
    /// Whether native cleanup commands (not undoable) may run without a code.
    #[serde(default)]
    pub allow_native_commands: bool,
    /// Largest plan, in bytes, one apply may run without a code. Absent: no
    /// limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
}

impl Policy {
    pub fn new(settings: &PolicySettings, created_at: Timestamp, by: HumanSurface) -> Self {
        Self {
            schema: schema_tag("policy"),
            enabled: settings.enabled,
            created_at,
            approved_by: by,
            expires_at: settings.expires_at,
            allow_user_data: settings.allow_user_data,
            allow_native_commands: settings.allow_native_commands,
            max_bytes: settings.max_bytes,
        }
    }

    pub fn settings(&self) -> PolicySettings {
        PolicySettings {
            enabled: self.enabled,
            expires_at: self.expires_at,
            allow_user_data: self.allow_user_data,
            allow_native_commands: self.allow_native_commands,
            max_bytes: self.max_bytes,
        }
    }

    /// blake3 over the canonical JSON of the whole document.
    pub fn hash(&self) -> PolicyHash {
        // Serializing plain data cannot fail.
        let v = serde_json::to_value(self).expect("policy serializes to JSON");
        let canonical = canonical::to_canonical_string(&v);
        PolicyHash(blake3::hash(canonical.as_bytes()).to_hex().to_string())
    }

    /// The 4-character code a human types to turn on or widen this policy.
    /// It is the first four hex characters of a BLAKE3 hash over the
    /// settings the human agrees to (`enabled`, `allow_user_data`,
    /// `allow_native_commands`, `max_bytes`, `expires_at`), not over
    /// `created_at` or `approved_by`. So every surface shows the same code
    /// for the same settings, and a code shown before a save is still right
    /// when the saved document is stamped later. Surfaces use this, never
    /// [`PolicyHash`], for the prompt.
    pub fn confirmation_code(&self) -> String {
        self.code_hash().confirmation_code()
    }

    /// Whether `typed` is [`Policy::confirmation_code`] (whitespace and
    /// letter case ignored).
    pub fn matches_code(&self, typed: &str) -> bool {
        self.code_hash().matches_code(typed)
    }

    fn code_hash(&self) -> PolicyHash {
        let v = serde_json::json!({
            "schema": "kitx9-sweep/policy-code@1",
            "enabled": self.enabled,
            "allow_user_data": self.allow_user_data,
            "allow_native_commands": self.allow_native_commands,
            "max_bytes": self.max_bytes,
            "expires_at": self.expires_at,
        });
        let canonical = canonical::to_canonical_string(&v);
        PolicyHash(blake3::hash(canonical.as_bytes()).to_hex().to_string())
    }

    /// Whether this is a document this version understands.
    pub fn is_known_schema(&self) -> bool {
        self.schema == schema_tag("policy")
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        self.expires_at.is_some_and(|e| now >= e)
    }

    /// The state of this document at `now`.
    pub fn state(&self, now: Timestamp) -> PolicyState {
        if !self.is_known_schema() {
            PolicyState::Invalid
        } else if !self.enabled {
            PolicyState::Off
        } else if self.is_expired(now) {
            PolicyState::Expired
        } else {
            PolicyState::On
        }
    }

    /// Whether storing `self` in place of `current` lets more plans run
    /// without a code. Turning it off is never a widening. Turning it on (or
    /// back on after expiry), allowing user data or native commands, raising
    /// or removing `max_bytes` and extending or removing the expiry are.
    /// `current` is `None` when no readable policy is stored.
    pub fn widens(&self, current: Option<&Policy>, now: Timestamp) -> bool {
        if !self.enabled {
            return false;
        }
        let Some(cur) = current.filter(|c| c.state(now) == PolicyState::On) else {
            return true;
        };
        (self.allow_user_data && !cur.allow_user_data)
            || (self.allow_native_commands && !cur.allow_native_commands)
            || looser_limit(self.max_bytes, cur.max_bytes)
            || looser_limit(self.expires_at, cur.expires_at)
    }

    /// Why this policy does not cover `plan` at `now`; empty when it does.
    /// Off and expired policies report only that. Otherwise every item gap
    /// is reported once, in a fixed order.
    pub fn gaps(&self, plan: &Plan, now: Timestamp) -> Vec<PolicyGap> {
        match self.state(now) {
            PolicyState::Invalid => return vec![PolicyGap::PolicyInvalid],
            PolicyState::Off => return vec![PolicyGap::PolicyOff],
            PolicyState::Expired => return vec![PolicyGap::PolicyExpired],
            PolicyState::On => {}
        }
        let mut gaps = Vec::new();
        let mut add = |g: PolicyGap| {
            if !gaps.contains(&g) {
                gaps.push(g);
            }
        };
        for p in &plan.items {
            match p.item.risk {
                Risk::Regenerable | Risk::Redownload => {}
                Risk::UserData if self.allow_user_data => {}
                Risk::UserData => add(PolicyGap::UserDataItem),
                Risk::Protected => add(PolicyGap::ProtectedItem),
            }
            if matches!(p.action, PlanAction::NativeCommand { .. }) && !self.allow_native_commands {
                add(PolicyGap::NativeCommandItem);
            }
        }
        if let Some(max) = self.max_bytes
            && plan_bytes(plan) > max
        {
            add(PolicyGap::OverMaxBytes);
        }
        gaps.sort();
        gaps
    }
}

/// Whether limit `new` allows more than `old`; `None` is no limit.
fn looser_limit<T: Ord>(new: Option<T>, old: Option<T>) -> bool {
    match (new, old) {
        (None, Some(_)) => true,
        (Some(n), Some(o)) => n > o,
        _ => false,
    }
}

/// The size of a plan measured against `max_bytes`: the larger of its
/// logical and reclaimable totals.
pub fn plan_bytes(plan: &Plan) -> u64 {
    let b = plan.totals.bytes;
    b.bytes_logical.max(b.bytes_reclaimable)
}

/// The state of the stored policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PolicyState {
    /// No policy is stored, or it is turned off.
    Off,
    /// Enabled and not expired: covered plans run without a code.
    On,
    /// Enabled, but past `expires_at`: covers nothing.
    Expired,
    /// `policy.json` exists but cannot be read or has an unknown schema:
    /// treated as off.
    Invalid,
}

impl PolicyState {
    pub const ALL: [PolicyState; 4] = [
        PolicyState::Off,
        PolicyState::On,
        PolicyState::Expired,
        PolicyState::Invalid,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            PolicyState::Off => "off",
            PolicyState::On => "on",
            PolicyState::Expired => "expired",
            PolicyState::Invalid => "invalid",
        }
    }

    /// Message key of the human wording.
    pub fn label_key(self) -> String {
        format!("policy.state.{}", self.code())
    }
}

/// Why the policy did not cover a plan. The order is the report order.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PolicyGap {
    /// Auto-approve is off (or no policy is stored).
    PolicyOff,
    /// The policy is past its `expires_at`.
    PolicyExpired,
    /// `policy.json` cannot be read; treated as off.
    PolicyInvalid,
    /// An item has risk `user_data` and the policy does not allow it.
    UserDataItem,
    /// An item has risk `protected` (never covered).
    ProtectedItem,
    /// An item runs a native command and the policy does not allow it.
    NativeCommandItem,
    /// The plan is larger than `max_bytes`.
    OverMaxBytes,
    /// An item is not what its rule finds on disk now (another path, risk,
    /// category, object or a larger size, or it is held, protected, too
    /// young or contains another item). Checked only when everything else
    /// is covered, by re-deriving every item through its rule.
    ItemNotFromRule,
}

impl PolicyGap {
    pub const ALL: [PolicyGap; 8] = [
        PolicyGap::PolicyOff,
        PolicyGap::PolicyExpired,
        PolicyGap::PolicyInvalid,
        PolicyGap::UserDataItem,
        PolicyGap::ProtectedItem,
        PolicyGap::NativeCommandItem,
        PolicyGap::OverMaxBytes,
        PolicyGap::ItemNotFromRule,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            PolicyGap::PolicyOff => "policy_off",
            PolicyGap::PolicyExpired => "policy_expired",
            PolicyGap::PolicyInvalid => "policy_invalid",
            PolicyGap::UserDataItem => "user_data_item",
            PolicyGap::ProtectedItem => "protected_item",
            PolicyGap::NativeCommandItem => "native_command_item",
            PolicyGap::OverMaxBytes => "over_max_bytes",
            PolicyGap::ItemNotFromRule => "item_not_from_rule",
        }
    }

    /// Message key of the human wording.
    pub fn message_key(self) -> String {
        format!("policy.gap.{}", self.code())
    }
}

/// One reason in `pending@1` `policy_gaps`: a stable code and its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PolicyGapView {
    pub code: PolicyGap,
    pub message: String,
}

impl PolicyGapView {
    pub fn render(gap: PolicyGap, lang: Lang) -> Self {
        Self {
            code: gap,
            message: i18n::text(lang, &gap.message_key()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bytes, Category, Item, ItemId, Os, PlanItem, RuleId};

    const NOW: Timestamp = Timestamp(1_000_000);

    fn on() -> PolicySettings {
        PolicySettings {
            enabled: true,
            ..PolicySettings::default()
        }
    }

    fn policy(s: PolicySettings) -> Policy {
        Policy::new(&s, NOW, HumanSurface::Tty)
    }

    fn item(path: &str, risk: Risk, bytes: u64) -> Item {
        Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Go,
            risk,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: bytes,
                bytes_reclaimable: bytes,
                estimate: false,
            },
            reason_key: "r".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        }
    }

    fn plan(items: Vec<(Risk, bool, u64)>) -> Plan {
        let items = items
            .into_iter()
            .enumerate()
            .map(|(i, (risk, native, bytes))| PlanItem {
                item: item(&format!("/p/{i}"), risk, bytes),
                action: if native {
                    PlanAction::NativeCommand {
                        program: "go".into(),
                        args: vec!["clean".into()],
                    }
                } else {
                    PlanAction::Trash
                },
            })
            .collect();
        Plan::new(Os::Linux, NOW, items)
    }

    #[test]
    fn document_shape_and_hash() {
        let p = policy(on());
        let json = serde_json::to_value(&p).unwrap();
        assert_eq!(json["schema"], "kitx9-sweep/policy@1");
        assert_eq!(json["approved_by"], "tty");
        assert!(json.get("expires_at").is_none());
        assert!(json.get("max_bytes").is_none());
        assert_eq!(p.hash().as_str().len(), 64);
        assert_eq!(p.hash(), p.clone().hash(), "stable");
        let mut q = p.clone();
        q.allow_user_data = true;
        assert_ne!(p.hash(), q.hash(), "any change changes the hash");
        let back: Policy = serde_json::from_value(json).unwrap();
        assert_eq!(back, p);
        let mut extra = serde_json::to_value(&p).unwrap();
        extra["allow_everything"] = true.into();
        assert!(serde_json::from_value::<Policy>(extra).is_err());
    }

    #[test]
    fn code_is_the_first_four_hex_characters() {
        let h = PolicyHash(format!("ab12{}", "0".repeat(60)));
        assert_eq!(h.confirmation_code(), "AB12");
        assert!(h.matches_code(" ab12\n"));
        assert!(!h.matches_code("ab1"));
        assert!(!h.matches_code(h.as_str()));
    }

    #[test]
    fn code_follows_the_settings_not_the_stamp() {
        let base = policy(on());
        let code = base.confirmation_code();
        assert_eq!(code.len(), 4);
        assert!(base.matches_code(&code.to_lowercase()));

        let mut later = base.clone();
        later.created_at = Timestamp(base.created_at.0 + 5_000);
        later.approved_by = HumanSurface::Gui;
        assert_eq!(later.confirmation_code(), code);
        assert_ne!(later.hash(), base.hash());

        let mut changed = Vec::new();
        let mut p = base.clone();
        p.enabled = false;
        changed.push(p);
        let mut p = base.clone();
        p.allow_user_data = !p.allow_user_data;
        changed.push(p);
        let mut p = base.clone();
        p.allow_native_commands = !p.allow_native_commands;
        changed.push(p);
        let mut p = base.clone();
        p.max_bytes = Some(p.max_bytes.unwrap_or(0) + 1);
        changed.push(p);
        let mut p = base.clone();
        p.expires_at = Some(Timestamp(p.expires_at.map_or(1, |t| t.0 + 1)));
        changed.push(p);
        for p in changed {
            // A 4-character code can collide by chance; the hashes cannot.
            assert_ne!(p.code_hash(), base.code_hash(), "{p:?}");
        }
    }

    #[test]
    fn states() {
        assert_eq!(policy(on()).state(NOW), PolicyState::On);
        assert_eq!(
            policy(PolicySettings::default()).state(NOW),
            PolicyState::Off
        );
        let exp = policy(PolicySettings {
            expires_at: Some(NOW.plus_ms(10)),
            ..on()
        });
        assert_eq!(exp.state(NOW.plus_ms(9)), PolicyState::On);
        assert_eq!(exp.state(NOW.plus_ms(10)), PolicyState::Expired);
        let mut odd = policy(on());
        odd.schema = "kitx9-sweep/policy@9".into();
        assert_eq!(odd.state(NOW), PolicyState::Invalid);
    }

    #[test]
    fn widening_and_narrowing() {
        let base = policy(PolicySettings {
            max_bytes: Some(100),
            expires_at: Some(NOW.plus_hours(1)),
            ..on()
        });
        let with = |f: &dyn Fn(&mut PolicySettings)| {
            let mut s = base.settings();
            f(&mut s);
            policy(s)
        };
        // From nothing, off or expired, enabling widens.
        assert!(base.widens(None, NOW));
        assert!(base.widens(Some(&with(&|s| s.enabled = false)), NOW));
        assert!(base.widens(Some(&base), NOW.plus_hours(2)));
        // Each guard rail loosened widens.
        assert!(with(&|s| s.allow_user_data = true).widens(Some(&base), NOW));
        assert!(with(&|s| s.allow_native_commands = true).widens(Some(&base), NOW));
        assert!(with(&|s| s.max_bytes = Some(101)).widens(Some(&base), NOW));
        assert!(with(&|s| s.max_bytes = None).widens(Some(&base), NOW));
        assert!(with(&|s| s.expires_at = None).widens(Some(&base), NOW));
        assert!(with(&|s| s.expires_at = Some(NOW.plus_hours(2))).widens(Some(&base), NOW));
        // Same, tighter, or off does not.
        assert!(!base.widens(Some(&base), NOW));
        assert!(!with(&|s| s.max_bytes = Some(50)).widens(Some(&base), NOW));
        assert!(!with(&|s| s.expires_at = Some(NOW.plus_ms(1))).widens(Some(&base), NOW));
        assert!(!with(&|s| s.enabled = false).widens(None, NOW));
        let wide = with(&|s| {
            s.allow_user_data = true;
            s.allow_native_commands = true;
            s.max_bytes = None;
        });
        assert!(!base.widens(Some(&wide), NOW));
    }

    #[test]
    fn coverage_and_gaps() {
        let p = policy(on());
        let ok = plan(vec![
            (Risk::Regenerable, false, 10),
            (Risk::Redownload, false, 10),
        ]);
        assert!(p.gaps(&ok, NOW).is_empty());

        let mixed = plan(vec![
            (Risk::UserData, false, 10),
            (Risk::UserData, false, 10),
            (Risk::Regenerable, true, 10),
        ]);
        assert_eq!(
            p.gaps(&mixed, NOW),
            vec![PolicyGap::UserDataItem, PolicyGap::NativeCommandItem]
        );
        let loose = policy(PolicySettings {
            allow_user_data: true,
            allow_native_commands: true,
            ..on()
        });
        assert!(loose.gaps(&mixed, NOW).is_empty());

        let capped = policy(PolicySettings {
            max_bytes: Some(20),
            ..on()
        });
        assert!(capped.gaps(&ok, NOW).is_empty(), "20 bytes is within 20");
        let big = plan(vec![(Risk::Regenerable, false, 21)]);
        assert_eq!(capped.gaps(&big, NOW), vec![PolicyGap::OverMaxBytes]);

        let prot = plan(vec![(Risk::Protected, false, 1)]);
        assert_eq!(loose.gaps(&prot, NOW), vec![PolicyGap::ProtectedItem]);

        assert_eq!(
            policy(PolicySettings::default()).gaps(&ok, NOW),
            vec![PolicyGap::PolicyOff]
        );
        let exp = policy(PolicySettings {
            expires_at: Some(NOW),
            ..on()
        });
        assert_eq!(exp.gaps(&mixed, NOW), vec![PolicyGap::PolicyExpired]);
    }

    #[test]
    fn gap_codes_match_serde_and_have_text() {
        for g in PolicyGap::ALL {
            assert_eq!(serde_json::to_value(g).unwrap(), g.code());
            for lang in [Lang::En, Lang::Vi] {
                let v = PolicyGapView::render(g, lang);
                assert!(!v.message.is_empty() && v.message != g.message_key());
            }
        }
    }
}
