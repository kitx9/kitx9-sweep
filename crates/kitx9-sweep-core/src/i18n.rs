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
#[serde(rename_all = "kebab-case")]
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

/// Looks up `key` and replaces each `{name}` with its value from `args`.
pub fn format(lang: Lang, key: &str, args: &[(&str, &str)]) -> String {
    let mut s = text(lang, key);
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), value);
    }
    s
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
        }
        for s in LangSource::ALL {
            assert!(en.contains_key(&s.label_key()), "{}", s.label_key());
        }
        for l in Lang::ALL {
            assert!(en.contains_key(&format!("lang.{}", l.code())));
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

    #[test]
    fn format_fills_placeholders_and_falls_back() {
        let s = format(Lang::En, "error.not_implemented", &[("command", "scan")]);
        assert!(s.contains("scan") && !s.contains("{command}"), "{s}");
        assert_eq!(text(Lang::Vi, "no.such.key"), "no.such.key");
        assert_eq!(placeholders("a {x} b {y} {x}"), vec!["x", "y"]);
    }
}
