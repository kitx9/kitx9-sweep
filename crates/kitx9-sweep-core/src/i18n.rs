//! Localization: message catalogs embedded at compile time.
//!
//! Catalogs are TOML files in `crates/kitx9-sweep-core/i18n/<lang>.toml`
//! (see ADR 0005). Nested tables are flattened into dotted keys, so
//! `[error] not_implemented = "..."` is the key `error.not_implemented`.
//! Placeholders are written `{name}` and filled by [`format`].
//!
//! The language is chosen explicitly; the OS locale is never consulted.
//! Precedence: `--lang` flag > `KITX9_SWEEP_LANG` > config file > `en`.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Environment variable that selects the language.
pub const LANG_ENV: &str = "KITX9_SWEEP_LANG";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Vi,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::Vi];

    pub const fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Vi => "vi",
        }
    }

    fn source(self) -> &'static str {
        match self {
            Lang::En => include_str!("../i18n/en.toml"),
            Lang::Vi => include_str!("../i18n/vi.toml"),
        }
    }
}

impl std::str::FromStr for Lang {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim().to_ascii_lowercase();
        Lang::ALL
            .into_iter()
            .find(|l| l.code() == s)
            .ok_or_else(|| format!("unsupported language `{s}` (expected: en, vi)"))
    }
}

impl std::fmt::Display for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

/// Where the selected language came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LangSource {
    Flag,
    Env,
    Config,
    Default,
}

impl LangSource {
    pub const ALL: [LangSource; 4] = [
        LangSource::Flag,
        LangSource::Env,
        LangSource::Config,
        LangSource::Default,
    ];

    pub const fn code(self) -> &'static str {
        match self {
            LangSource::Flag => "flag",
            LangSource::Env => "env",
            LangSource::Config => "config",
            LangSource::Default => "default",
        }
    }

    /// Message key for the human-readable label.
    pub fn label_key(self) -> String {
        format!("lang_source.{}", self.code())
    }
}

/// Resolves the language from the three explicit sources. An invalid flag
/// value is an error (the user typed it); an invalid env or config value is
/// skipped so a stale setting cannot break every command.
pub fn resolve(
    flag: Option<&str>,
    env: Option<&str>,
    config: Option<&str>,
) -> Result<(Lang, LangSource), String> {
    if let Some(f) = flag {
        return f.parse().map(|l| (l, LangSource::Flag));
    }
    if let Some(l) = env.and_then(|e| e.parse().ok()) {
        return Ok((l, LangSource::Env));
    }
    if let Some(l) = config.and_then(|c| c.parse().ok()) {
        return Ok((l, LangSource::Config));
    }
    Ok((Lang::En, LangSource::Default))
}

type Catalog = BTreeMap<String, String>;

/// Parses a catalog source into flat dotted keys.
pub fn parse_catalog(src: &str) -> Result<Catalog, String> {
    let table: toml::Table = toml::from_str(src).map_err(|e| e.to_string())?;
    let mut out = Catalog::new();
    flatten("", &table, &mut out)?;
    Ok(out)
}

fn flatten(prefix: &str, table: &toml::Table, out: &mut Catalog) -> Result<(), String> {
    for (k, v) in table {
        let key = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        match v {
            toml::Value::String(s) => {
                out.insert(key, s.clone());
            }
            toml::Value::Table(t) => flatten(&key, t, out)?,
            _ => return Err(format!("catalog key `{key}` must be a string or table")),
        }
    }
    Ok(())
}

/// The embedded catalog for `lang`. Panics only if an embedded catalog is
/// malformed, which the test suite rules out.
pub fn catalog(lang: Lang) -> &'static Catalog {
    static EN: OnceLock<Catalog> = OnceLock::new();
    static VI: OnceLock<Catalog> = OnceLock::new();
    let cell = match lang {
        Lang::En => &EN,
        Lang::Vi => &VI,
    };
    cell.get_or_init(|| {
        parse_catalog(lang.source())
            .unwrap_or_else(|e| panic!("embedded catalog `{lang}` is invalid: {e}"))
    })
}

/// Looks up `key` in `lang`, falling back to English, then to the key itself.
pub fn text(lang: Lang, key: &str) -> String {
    catalog(lang)
        .get(key)
        .or_else(|| catalog(Lang::En).get(key))
        .cloned()
        .unwrap_or_else(|| key.to_owned())
}

/// Looks up `key` in `lang`, falling back to English; `None` when neither
/// catalog has it.
pub fn lookup(lang: Lang, key: &str) -> Option<String> {
    catalog(lang)
        .get(key)
        .or_else(|| catalog(Lang::En).get(key))
        .cloned()
}

/// Looks up `key` and replaces each `{name}` with its value from `args`.
pub fn format(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let mut s = text(lang, key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
}

/// The plural form for `count` in `lang`: `"one"` or `"other"`. Vietnamese has
/// no grammatical plural, so its catalog repeats the same text under both.
pub fn plural_form(lang: Lang, count: u64) -> &'static str {
    match (lang, count) {
        (Lang::En, 1) => "one",
        _ => "other",
    }
}

/// Like [`format`], for a message that depends on `count`: the catalog holds
/// `<key>_one` and `<key>_other`. `args` must carry the count placeholder.
pub fn format_plural(lang: Lang, key: &str, count: u64, args: &[(&str, &str)]) -> String {
    format(lang, &format!("{key}_{}", plural_form(lang, count)), args)
}

/// Placeholder names used in a message, sorted.
pub fn placeholders(message: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = message;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                out.push(after[..end].to_owned());
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    out.sort();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Category, ErrorCode, Risk};

    #[test]
    fn every_en_key_exists_in_vi() {
        let en = catalog(Lang::En);
        let vi = catalog(Lang::Vi);
        let missing: Vec<_> = en.keys().filter(|k| !vi.contains_key(*k)).collect();
        assert!(missing.is_empty(), "keys missing from vi.toml: {missing:?}");
        let extra: Vec<_> = vi.keys().filter(|k| !en.contains_key(*k)).collect();
        assert!(
            extra.is_empty(),
            "keys in vi.toml but not en.toml: {extra:?}"
        );
    }

    #[test]
    fn plural_messages_pick_one_or_other() {
        assert_eq!(plural_form(Lang::En, 0), "other");
        assert_eq!(plural_form(Lang::En, 1), "one");
        assert_eq!(plural_form(Lang::En, 2), "other");
        assert_eq!(plural_form(Lang::Vi, 1), "other");
        let one = format_plural(Lang::En, "purge.gone", 1, &[("count", "1")]);
        let many = format_plural(Lang::En, "purge.gone", 3, &[("count", "3")]);
        assert_eq!(one, "1 item was no longer in the trash.");
        assert_eq!(many, "3 items were no longer in the trash.");
    }

    #[test]
    fn plural_keys_come_in_pairs_and_no_message_hides_a_plural_in_parentheses() {
        for lang in [Lang::En, Lang::Vi] {
            let cat = catalog(lang);
            for (k, v) in cat {
                assert!(!v.contains("(s)") && !v.contains("(es)"), "`{k}` in {lang}");
                if let Some(base) = k.strip_suffix("_other") {
                    assert!(cat.contains_key(&format!("{base}_one")), "`{k}` in {lang}");
                }
            }
        }
    }

    #[test]
    fn placeholders_match_between_languages() {
        let en = catalog(Lang::En);
        let vi = catalog(Lang::Vi);
        for (k, v) in en {
            assert_eq!(
                placeholders(v),
                placeholders(&vi[k]),
                "placeholder mismatch in `{k}`"
            );
        }
    }

    #[test]
    fn enum_labels_and_error_messages_have_keys() {
        let en = catalog(Lang::En);
        for r in Risk::ALL {
            assert!(en.contains_key(&r.label_key()), "{}", r.label_key());
        }
        for c in Category::ALL {
            assert!(en.contains_key(&c.label_key()), "{}", c.label_key());
            assert!(en.contains_key(&c.note_key()), "{}", c.note_key());
        }
        for s in LangSource::ALL {
            assert!(en.contains_key(&s.label_key()), "{}", s.label_key());
        }
        for e in ErrorCode::ALL {
            assert!(en.contains_key(&e.message_key()), "{}", e.message_key());
        }
    }

    #[test]
    fn resolve_precedence() {
        use LangSource::*;
        assert_eq!(resolve(None, None, None), Ok((Lang::En, Default)));
        assert_eq!(resolve(None, None, Some("vi")), Ok((Lang::Vi, Config)));
        assert_eq!(resolve(None, Some("vi"), Some("en")), Ok((Lang::Vi, Env)));
        assert_eq!(
            resolve(Some("en"), Some("vi"), Some("vi")),
            Ok((Lang::En, Flag))
        );
        assert!(resolve(Some("fr"), None, None).is_err());
        // Invalid env/config values fall through instead of failing.
        assert_eq!(
            resolve(None, Some("fr"), Some("vi")),
            Ok((Lang::Vi, Config))
        );
        assert_eq!(resolve(None, Some(""), Some("xx")), Ok((Lang::En, Default)));
        assert_eq!(resolve(Some(" VI "), None, None), Ok((Lang::Vi, Flag)));
    }

    /// Keys the code builds with `format!` at run time, so no source line
    /// holds the whole key. Keys from `Risk`, `Category`, `LangSource`,
    /// `ErrorCode` and `Lang` are derived from their `ALL` lists instead, so
    /// only these remain. Add a key here only when it is built in code, and
    /// name the builder.
    const BUILT_AT_RUNTIME: &[&str] = &[
        // Read by the desktop app: apps/desktop/ui/scripts/gen-i18n.mjs copies
        // the plan_status and run_status sections into its shared catalogs.
        "plan_status.applied",
        "plan_status.approved",
        "plan_status.expired",
        "plan_status.pending",
        "run_status.completed",
        "run_status.failed",
        "run_status.partial",
        "run_status.undone",
        // `format!("status.next.{}")` in core/src/output.rs (PlanState::next_key).
        "status.next.pending_approval",
        "status.next.approved",
        "status.next.expired",
        "status.next.applied",
        "status.next.partly_applied",
        "status.next.undone",
        // `format!("doctor.status.{}")` in core/src/output.rs (DoctorCheckStatus::label_key).
        "doctor.status.ok",
        "doctor.status.warn",
        "doctor.status.fail",
        // `format!("time.{}_{unit}")` in kitx9-sweep-cli/src/output.rs (relative time).
        "time.in_minutes",
        "time.in_hours",
        "time.in_days",
        "time.ago_minutes",
        "time.ago_hours",
        "time.ago_days",
    ];

    /// Every `.rs` and rule `.toml` source under `crates/` and the desktop
    /// backend, concatenated. Catalogs are excluded because they hold the
    /// keys, not their uses.
    fn code_sources() -> String {
        fn walk(dir: &std::path::Path, out: &mut String) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let name = entry.file_name();
                if path.is_dir() {
                    if name != "target" && name != "i18n" {
                        walk(&path, out);
                    }
                } else if matches!(
                    path.extension().and_then(|e| e.to_str()),
                    Some("rs" | "toml")
                ) && let Ok(text) = std::fs::read_to_string(&path)
                {
                    out.push_str(&text);
                    out.push('\n');
                }
            }
        }
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let crates = manifest.parent().expect("crates directory");
        let mut out = String::new();
        walk(crates, &mut out);
        walk(&manifest.join("../../apps/desktop/src-tauri/src"), &mut out);
        out
    }

    #[test]
    fn every_en_key_is_used_in_code() {
        let mut used: Vec<String> = BUILT_AT_RUNTIME.iter().map(|k| k.to_string()).collect();
        for r in Risk::ALL {
            used.push(r.label_key());
        }
        for c in Category::ALL {
            used.push(c.label_key());
            used.push(c.note_key());
        }
        for s in LangSource::ALL {
            used.push(s.label_key());
        }
        // `RuleId::title_key` and `consequence_key` build these from the rule
        // id; a rule is in use when its reason key is.
        let sources = code_sources();
        for k in catalog(Lang::En).keys() {
            let Some(rule) = k
                .strip_suffix(".title")
                .or_else(|| k.strip_suffix(".consequence"))
                .filter(|r| r.starts_with("rule."))
            else {
                continue;
            };
            if sources.contains(&format!("\"{rule}.reason\"")) {
                used.push(k.clone());
            }
        }
        for e in ErrorCode::ALL {
            used.push(e.message_key());
        }
        for s in crate::PolicyState::ALL {
            used.push(s.label_key());
        }
        for g in crate::PolicyGap::ALL {
            used.push(g.message_key());
        }
        let unused: Vec<_> = catalog(Lang::En)
            .keys()
            .filter(|k| {
                // A plural pair is used through its base key.
                let base = k
                    .strip_suffix("_one")
                    .or_else(|| k.strip_suffix("_other"))
                    .filter(|b| {
                        catalog(Lang::En).contains_key(&format!("{b}_one"))
                            && catalog(Lang::En).contains_key(&format!("{b}_other"))
                    })
                    .unwrap_or(k);
                !used.iter().any(|u| u == *k || u == base)
                    && !sources.contains(&format!("\"{base}\""))
                    && !sources.contains(&format!("\"{k}\""))
            })
            .collect();
        assert!(
            unused.is_empty(),
            "catalog keys never used in code (remove them, or add a runtime-built key to BUILT_AT_RUNTIME): {unused:?}"
        );
    }

    #[test]
    fn format_fills_placeholders_and_falls_back() {
        let s = format(Lang::En, "error.not_implemented", &[("command", "scan")]);
        assert!(s.contains("scan") && !s.contains("{command}"), "{s}");
        assert_eq!(text(Lang::Vi, "no.such.key"), "no.such.key");
        assert_eq!(placeholders("a {x} b {y} {x}"), vec!["x", "y"]);
    }
}
