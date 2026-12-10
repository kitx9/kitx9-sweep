//! The rule file format.
//!
//! ```toml
//! [[rule]]
//! id = "go.build-cache"          # <group>.<name>
//! category = "go"                # kitx9_sweep_core::Category code
//! risk = "regenerable"           # regenerable | redownload | user_data
//! scope = "global"               # global | projects
//! reason_key = "rule.go.build-cache.reason"   # message key (i18n)
//! cost_key = "rule.go.build-cache.cost"       # optional message key
//! dir_names = []                 # projects scope: directory names to match
//! markers = []                   # projects scope: a sibling that must exist
//!                                # next to a matched directory (any one of
//!                                # these names, e.g. "Cargo.toml" for "target")
//!
//! [rule.paths]                   # at least one OS; templates use `/`
//! macos = ["{cache}/go-build"]
//! windows = ["{local_app_data}/go-build"]
//! linux = ["{cache}/go-build"]
//!
//! [rule.native]                  # optional: the tool's own cleanup command
//! program = "go"
//! args = ["clean", "-cache"]
//! path_query = ["env", "GOCACHE"]  # optional: args that print the real path
//! native_only = false            # optional: measure paths only; never move or delete them
//!
//! [rule.condition]               # optional, global rules only: see below
//! kind = "recorded_path_missing"
//! field = "cwd"
//! files = "*.jsonl"
//! ```
//!
//! `protected` is not a valid rule risk: protection comes only from the
//! protected list.
//!
//! # Conditions
//!
//! A `[rule.condition]` is an extra test every entry a global rule resolves
//! to must pass before it becomes a candidate. The scanner evaluates it once
//! per folder holding the entries (the parent of each entry), and the engine
//! evaluates it again before apply and before an auto-approved plan, so an
//! entry whose folder changed since the scan is skipped. Every condition
//! fails closed: when the engine cannot read what it needs, nothing in the
//! folder is a candidate.
//!
//! * `kind = "recorded_path_missing"`: the folder holds record files in the
//!   JSON Lines format (`files`, a single-component glob such as `*.jsonl`).
//!   The engine reads only the start of a few of the newest of them, takes
//!   the top-level string `field` (for example `cwd`) from the first lines,
//!   and accepts the folder only when it found at least one value and every
//!   value is an absolute path that no longer exists. A path whose volume is
//!   not present (its first two components below the root are missing too)
//!   does not count as missing. The rule's `min_age_days` also applies to the
//!   newest record file in the folder, so a folder used recently is kept
//!   whole.
//!
//!   ```toml
//!   [rule.condition]
//!   kind = "recorded_path_missing"
//!   field = "cwd"
//!   files = "*.jsonl"
//!   ```
//!
//! * `kind = "keep_link_target"`: `links` names, per OS, launcher links whose
//!   targets must stay. Each link is read, never followed; its target must
//!   lie in the folder, and the entry holding it is kept. The `keep_newest`
//!   newest entries of the folder (by modification time) are kept as well.
//!   When no link exists, a link cannot be read, or a target lies outside
//!   the folder, nothing in the folder is a candidate.
//!
//!   ```toml
//!   [rule.condition]
//!   kind = "keep_link_target"
//!   keep_newest = 1
//!   links.macos = ["{home}/.local/bin/tool"]
//!   ```

use std::collections::BTreeSet;
use std::path::PathBuf;

use kitx9_sweep_core::{Category, Os, Risk, RuleId};
use serde::Deserialize;

use crate::vars::{self, PathVars};
use crate::{EMBEDDED_RULES, RulesError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Global caches at fixed locations.
    Global,
    /// Build output inside project roots the user declares.
    Projects,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OsPaths {
    #[serde(default)]
    pub macos: Vec<String>,
    #[serde(default)]
    pub windows: Vec<String>,
    #[serde(default)]
    pub linux: Vec<String>,
}

impl OsPaths {
    pub fn for_os(&self, os: Os) -> &[String] {
        match os {
            Os::Macos => &self.macos,
            Os::Windows => &self.windows,
            Os::Linux => &self.linux,
        }
    }
}

/// An extra test each entry of a global rule must pass (see the module
/// documentation, "Conditions").
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// The folder's JSON Lines records name paths (in `field`) that no
    /// longer exist.
    RecordedPathMissing {
        /// Top-level string field of each record, such as `cwd`.
        field: String,
        /// Single-component glob of the record files, such as `*.jsonl`.
        files: String,
    },
    /// Keeps the entries that launcher links point at, and the newest ones.
    KeepLinkTarget {
        /// Link templates per OS; read with `readlink`, never followed.
        links: OsPaths,
        /// How many of the newest entries to keep as well.
        #[serde(default)]
        keep_newest: u32,
    },
}

/// The most entries a `keep_link_target` condition may keep by age.
pub const MAX_KEEP_NEWEST: u32 = 16;

/// A tool's own cleanup command, run through the engine's `ToolRunner` port.
/// Native commands are never undoable.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NativeCommand {
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    /// Arguments that make the tool print its real data path.
    #[serde(default)]
    pub path_query: Option<Vec<String>>,
    /// When `true`, the rule's paths are measured only; the engine must run
    /// the native command and never move or delete the paths itself.
    #[serde(default)]
    pub native_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleDef {
    pub id: RuleId,
    pub category: Category,
    pub risk: Risk,
    pub scope: Scope,
    pub reason_key: String,
    #[serde(default)]
    pub cost_key: Option<String>,
    /// Optional minimum age (in days) before items matched by this rule are eligible.
    #[serde(default)]
    pub min_age_days: Option<u32>,
    #[serde(default)]
    pub paths: OsPaths,
    #[serde(default)]
    pub dir_names: Vec<String>,
    /// Projects scope: names of files or directories of which at least one
    /// must exist in the parent of a matched directory, so a `target` with
    /// no `Cargo.toml` beside it is never a candidate. Plain names only.
    #[serde(default)]
    pub markers: Vec<String>,
    #[serde(default)]
    pub native: Option<NativeCommand>,
    /// Global scope: an extra test each resolved entry must pass.
    #[serde(default)]
    pub condition: Option<Condition>,
}

impl RuleDef {
    /// Whether this rule has anything to do on `os`.
    pub fn applies_to(&self, os: Os) -> bool {
        match self.scope {
            Scope::Global => !self.paths.for_os(os).is_empty(),
            Scope::Projects => true,
        }
    }

    /// Expands this rule's path templates for the running OS.
    pub fn expand_paths(&self, vars: &PathVars) -> Result<Vec<PathBuf>, RulesError> {
        self.paths
            .for_os(vars.os)
            .iter()
            .map(|t| vars::expand(t, vars))
            .collect()
    }

    fn validate(&self) -> Result<(), RulesError> {
        let invalid = |message: String| RulesError::Invalid {
            rule: self.id.to_string(),
            message,
        };
        if self.risk == Risk::Protected {
            return Err(invalid(
                "risk `protected` is reserved for the protected list".into(),
            ));
        }
        if self.reason_key.is_empty() || self.cost_key.as_deref() == Some("") {
            return Err(invalid("empty message key".into()));
        }
        if self.min_age_days == Some(0) {
            return Err(invalid("min_age_days must be at least 1".into()));
        }
        match self.scope {
            Scope::Global if Os::ALL.iter().all(|os| self.paths.for_os(*os).is_empty()) => {
                return Err(invalid("global rule without paths for any OS".into()));
            }
            Scope::Projects if self.dir_names.is_empty() => {
                return Err(invalid("projects rule without dir_names".into()));
            }
            Scope::Projects if self.markers.is_empty() => {
                return Err(invalid("projects rule without markers".into()));
            }
            Scope::Global if !self.markers.is_empty() => {
                return Err(invalid("markers are only valid for projects rules".into()));
            }
            _ => {}
        }
        if let Some(bad) = self.markers.iter().find(|m| !is_plain_name(m)) {
            return Err(invalid(format!(
                "marker `{bad}` must be a plain file or directory name"
            )));
        }
        if let Some(condition) = &self.condition {
            self.validate_condition(condition).map_err(invalid)?;
        }
        if let Some(native) = &self.native
            && native.program.trim().is_empty()
        {
            return Err(invalid("native command without program".into()));
        }
        for os in Os::ALL {
            for t in self.paths.for_os(os) {
                vars::validate(t, os).map_err(|e| invalid(e.to_string()))?;
            }
        }
        Ok(())
    }
}

impl RuleDef {
    fn validate_condition(&self, condition: &Condition) -> Result<(), String> {
        if self.scope != Scope::Global {
            return Err("conditions are only valid for global rules".into());
        }
        if self.native.as_ref().is_some_and(|n| n.native_only) {
            return Err("a native_only rule cannot have a condition".into());
        }
        match condition {
            Condition::RecordedPathMissing { field, files } => {
                if field.trim().is_empty() || field.contains('\0') {
                    return Err("recorded_path_missing needs a field name".into());
                }
                if !is_plain_name(&files.replace('*', "x")) {
                    return Err(format!(
                        "recorded_path_missing files `{files}` must be a single-component glob"
                    ));
                }
            }
            Condition::KeepLinkTarget { links, keep_newest } => {
                if *keep_newest > MAX_KEEP_NEWEST {
                    return Err(format!("keep_newest must be at most {MAX_KEEP_NEWEST}"));
                }
                for os in Os::ALL {
                    if !self.paths.for_os(os).is_empty() && links.for_os(os).is_empty() {
                        return Err(format!("keep_link_target without links for {os}"));
                    }
                    for t in links.for_os(os) {
                        if t.contains('*') {
                            return Err(format!("link `{t}` must not contain a wildcard"));
                        }
                        vars::validate(t, os).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        Ok(())
    }
}

/// A single path component: not empty, not `.` or `..`, no separator and no
/// wildcard, so a marker can only name an entry in the matched directory's
/// parent.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '*', '?', ':', '\0'])
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    #[serde(default)]
    rule: Vec<RuleDef>,
}

/// A validated set of rules with unique ids.
#[derive(Debug, Clone, Default)]
pub struct RuleSet {
    rules: Vec<RuleDef>,
}

impl RuleSet {
    /// Parses and validates the rules embedded in the binary.
    pub fn embedded() -> Result<Self, RulesError> {
        Self::from_sources(EMBEDDED_RULES.iter().copied())
    }

    /// Parses and validates rule files given as (name, contents) pairs.
    pub fn from_sources<'a>(
        sources: impl IntoIterator<Item = (&'a str, &'a str)>,
    ) -> Result<Self, RulesError> {
        let mut rules = Vec::new();
        let mut ids = BTreeSet::new();
        for (file, src) in sources {
            let parsed: RuleFile = toml::from_str(src).map_err(|e| RulesError::Parse {
                file: file.to_owned(),
                message: e.to_string(),
            })?;
            for rule in parsed.rule {
                rule.validate()?;
                if !ids.insert(rule.id.clone()) {
                    return Err(RulesError::Invalid {
                        rule: rule.id.to_string(),
                        message: "duplicate id".into(),
                    });
                }
                rules.push(rule);
            }
        }
        Ok(Self { rules })
    }

    pub fn all(&self) -> &[RuleDef] {
        &self.rules
    }

    pub fn for_os(&self, os: Os) -> impl Iterator<Item = &RuleDef> {
        self.rules.iter().filter(move |r| r.applies_to(os))
    }

    pub fn get(&self, id: &RuleId) -> Option<&RuleDef> {
        self.rules.iter().find(|r| &r.id == id)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;
    use kitx9_sweep_core::i18n::{Lang, catalog};

    #[test]
    fn embedded_rules_parse_and_validate() {
        let set = RuleSet::embedded().unwrap();
        assert!(!set.all().is_empty());
        assert!(set.for_os(Os::Macos).count() >= 3);
        assert!(set.for_os(Os::Windows).count() >= 2);
        assert!(set.for_os(Os::Linux).count() >= 2);

        let mut ids = BTreeSet::new();
        for rule in set.all() {
            assert!(ids.insert(&rule.id), "duplicate rule id: {}", rule.id);
        }

        for (file, src) in EMBEDDED_RULES {
            let file_set = RuleSet::from_sources([(*file, *src)]).unwrap();
            for rule in file_set.all() {
                let expected = format!("{}.toml", rule.category.code().replace('_', "-"));
                // Browser rules are split into downloaded automation browsers and web caches.
                let is_browser_split =
                    matches!(*file, "browser-automation.toml" | "web-cache.toml")
                        && rule.category == Category::Browser;
                assert!(
                    *file == expected || is_browser_split,
                    "rule `{}` category must match its file `{file}`",
                    rule.id
                );
            }
        }
    }

    #[test]
    fn rule_message_keys_exist_in_catalog() {
        for lang in Lang::ALL {
            let cat = catalog(lang);
            for rule in RuleSet::embedded().unwrap().all() {
                assert!(
                    cat.contains_key(&rule.reason_key),
                    "missing `{}` in `{lang}` catalog",
                    rule.reason_key
                );
                if let Some(k) = &rule.cost_key {
                    assert!(cat.contains_key(k), "missing `{k}` in `{lang}` catalog");
                }
                // The plain-language title and consequence the desktop app
                // shows instead of the rule id.
                for k in [rule.id.title_key(), rule.id.consequence_key()] {
                    assert!(cat.contains_key(&k), "missing `{k}` in `{lang}` catalog");
                }
            }
        }
    }

    #[test]
    fn parses_min_age_days() {
        let base = r#"
            [[rule]]
            id = "temp.sample"
            category = "temp"
            risk = "regenerable"
            scope = "global"
            reason_key = "rule.temp.sample.reason"
            paths.windows = ["{temp}/*"]
        "#;
        let without_age = RuleSet::from_sources([("a.toml", base)]).unwrap();
        assert_eq!(without_age.all()[0].min_age_days, None);

        let with_age = format!("{base}\nmin_age_days = 7");
        let parsed = RuleSet::from_sources([("a.toml", with_age.as_str())]).unwrap();
        assert_eq!(parsed.all()[0].min_age_days, Some(7));

        let zero_age = format!("{base}\nmin_age_days = 0");
        assert!(RuleSet::from_sources([("a.toml", zero_age.as_str())]).is_err());
    }

    #[test]
    fn no_rule_path_overlaps_protected_list() {
        use crate::{ProtectedList, ProtectedMatch, Var};

        let set = RuleSet::embedded().unwrap();
        let test_cases = [
            (
                Os::Macos,
                PathVars::new(Os::Macos)
                    .with(Var::Home, "/Users/user")
                    .with(Var::Cache, "/Users/user/Library/Caches")
                    .with(Var::Config, "/Users/user/Library/Application Support")
                    .with(Var::Data, "/Users/user/Library/Application Support")
                    .with(Var::Temp, "/var/folders/xx/yy/T")
                    .with(Var::Downloads, "/Users/user/Downloads"),
                "/Users/user/Library/Application Support/kitx9-sweep",
            ),
            (
                Os::Windows,
                PathVars::new(Os::Windows)
                    .with(Var::Home, "C:/Users/user")
                    .with(Var::Cache, "C:/Users/user/AppData/Local")
                    .with(Var::Config, "C:/Users/user/AppData/Roaming")
                    .with(Var::Data, "C:/Users/user/AppData/Local")
                    .with(Var::Temp, "C:/Users/user/AppData/Local/Temp")
                    .with(Var::AppData, "C:/Users/user/AppData/Roaming")
                    .with(Var::LocalAppData, "C:/Users/user/AppData/Local")
                    .with(Var::Downloads, "C:/Users/user/Downloads"),
                "C:/Users/user/AppData/Local/kitx9-sweep",
            ),
            (
                Os::Linux,
                PathVars::new(Os::Linux)
                    .with(Var::Home, "/home/user")
                    .with(Var::Cache, "/home/user/.cache")
                    .with(Var::Config, "/home/user/.config")
                    .with(Var::Data, "/home/user/.local/share")
                    .with(Var::Temp, "/tmp")
                    .with(Var::Downloads, "/home/user/Downloads"),
                "/home/user/.local/state/kitx9-sweep",
            ),
        ];

        for (os, vars, state_dir) in test_cases {
            let mut protected = ProtectedList::embedded(&vars).unwrap();
            protected.add_path(state_dir);
            // Projects rules have no fixed paths; they match by directory name.
            for rule in set.for_os(os).filter(|r| r.scope == Scope::Global) {
                let paths = rule.expand_paths(&vars).unwrap();
                assert!(
                    !paths.is_empty(),
                    "rule `{}` should have expanded paths on {os}",
                    rule.id
                );
                for path in paths {
                    let hit = protected.check(&path);
                    // A catch-all such as `{cache}/*` may list an entry that
                    // holds a protected path; the guard refuses that entry
                    // and keeps the others. It must never be inside one.
                    let catch_all = path.to_string_lossy().ends_with('*');
                    if catch_all && matches!(hit, Some(ProtectedMatch::Contains(_))) {
                        continue;
                    }
                    assert!(
                        hit.is_none(),
                        "rule `{}` on {os} path `{}` overlaps protected list: {hit:?}",
                        rule.id,
                        path.display()
                    );
                }
            }
        }
    }

    #[test]
    fn rejects_bad_rules() {
        let protected = r#"
            [[rule]]
            id = "x.y"
            category = "other"
            risk = "protected"
            scope = "global"
            reason_key = "k"
            paths.linux = ["{home}/x"]
        "#;
        assert!(RuleSet::from_sources([("a.toml", protected)]).is_err());
        let windows_var_on_linux = protected
            .replace("\"protected\"", "\"regenerable\"")
            .replace("{home}", "{local_app_data}");
        assert!(RuleSet::from_sources([("a.toml", windows_var_on_linux.as_str())]).is_err());
        let ok = protected.replace("\"protected\"", "\"regenerable\"");
        assert!(RuleSet::from_sources([("a.toml", ok.as_str())]).is_ok());
        assert!(RuleSet::from_sources([("a.toml", ok.as_str()), ("b.toml", ok.as_str())]).is_err());
        let unknown_field = format!("{ok}\nextra = 1");
        assert!(RuleSet::from_sources([("a.toml", unknown_field.as_str())]).is_err());
    }

    #[test]
    fn projects_rules_need_plain_markers() {
        let base = r#"
            [[rule]]
            id = "rust.target"
            category = "rust"
            risk = "regenerable"
            scope = "projects"
            reason_key = "k"
            dir_names = ["target"]
        "#;
        assert!(matches!(
            RuleSet::from_sources([("a.toml", base)]),
            Err(RulesError::Invalid { ref message, .. }) if message.contains("markers")
        ));
        let ok = format!("{base}\nmarkers = [\"Cargo.toml\"]");
        let set = RuleSet::from_sources([("a.toml", ok.as_str())]).unwrap();
        assert_eq!(set.all()[0].markers, ["Cargo.toml"]);
        for bad in ["", ".", "..", "a/Cargo.toml", "..\\\\x", "*.toml"] {
            let src = format!("{base}\nmarkers = [{bad:?}]");
            assert!(
                RuleSet::from_sources([("a.toml", src.as_str())]).is_err(),
                "marker {bad:?} must be refused"
            );
        }

        let global_with_markers = r#"
            [[rule]]
            id = "x.y"
            category = "other"
            risk = "regenerable"
            scope = "global"
            reason_key = "k"
            paths.linux = ["{home}/x"]
            markers = ["Cargo.toml"]
        "#;
        assert!(RuleSet::from_sources([("a.toml", global_with_markers)]).is_err());
    }

    #[test]
    fn container_rules_are_native_only() {
        let set = RuleSet::embedded().unwrap();
        let containers: Vec<_> = set
            .all()
            .iter()
            .filter(|r| {
                r.category == Category::Containers || r.id.as_str().starts_with("containers.")
            })
            .collect();
        assert!(!containers.is_empty());
        for rule in containers {
            let native = rule
                .native
                .as_ref()
                .unwrap_or_else(|| panic!("rule `{}` must define [rule.native]", rule.id));
            assert!(native.native_only, "rule `{}` must be native_only", rule.id);
            assert!(!native.program.trim().is_empty());
        }
    }

    #[test]
    fn native_only_rule_without_program_fails_validation() {
        let base = r#"
            [[rule]]
            id = "containers.test"
            category = "containers"
            risk = "redownload"
            scope = "global"
            reason_key = "k"
            paths.linux = ["{data}/docker"]
        "#;
        let missing_program = format!(
            "{base}\n[rule.native]\nnative_only = true\nargs = [\"system\", \"prune\", \"-f\"]\n"
        );
        assert!(RuleSet::from_sources([("c.toml", missing_program.as_str())]).is_err());

        let empty_program =
            format!("{base}\n[rule.native]\nprogram = \"   \"\nnative_only = true\n");
        assert!(matches!(
            RuleSet::from_sources([("c.toml", empty_program.as_str())]),
            Err(RulesError::Invalid { .. })
        ));
    }

    #[test]
    fn expands_per_os() {
        let set = RuleSet::embedded().unwrap();
        let go = set.get(&RuleId::new("go.build-cache").unwrap()).unwrap();
        let vars =
            PathVars::new(Os::Windows).with(crate::Var::LocalAppData, "C:/Users/u/AppData/Local");
        let paths = go.expand_paths(&vars).unwrap();
        assert_eq!(paths.len(), 1);
        assert!(paths[0].ends_with("go-build"));
        assert!(
            go.native
                .as_ref()
                .is_some_and(|n| n.program == "go" && !n.native_only)
        );
    }

    #[test]
    fn session_memory_is_protected_and_transcripts_are_not() {
        use crate::{ProtectedList, Var};

        for (os, home, profiles) in [
            (
                Os::Macos,
                "/Users/u",
                "/Users/u/Library/Application Support/orca/claude-profiles/p1/home/projects/x/memory",
            ),
            (
                Os::Linux,
                "/home/u",
                "/home/u/.config/orca/claude-profiles/p1/home/projects/x/memory",
            ),
            (
                Os::Windows,
                "C:/Users/u",
                "C:/Users/u/AppData/Roaming/orca/claude-profiles/p1/home/projects/x/memory/a.md",
            ),
        ] {
            let vars = PathVars::new(os)
                .with(Var::Home, home)
                .with(
                    Var::Config,
                    match os {
                        Os::Macos => format!("{home}/Library/Application Support"),
                        Os::Linux => format!("{home}/.config"),
                        Os::Windows => format!("{home}/AppData/Roaming"),
                    },
                )
                .with(Var::AppData, format!("{home}/AppData/Roaming"));
            let list = ProtectedList::embedded(&vars).unwrap();
            let projects = format!("{home}/.claude/projects/-x-y");
            assert!(list.is_protected(Path::new(&format!("{projects}/memory"))));
            assert!(list.is_protected(Path::new(&format!("{projects}/memory/MEMORY.md"))));
            assert!(list.is_protected(Path::new(profiles)), "{profiles}");
            let session = "0f1e2d3c-4b5a-6978-8796-a5b4c3d2e1f0";
            assert!(!list.is_protected(Path::new(&format!("{projects}/{session}.jsonl"))));
            assert!(!list.is_protected(Path::new(&format!("{projects}/{session}"))));
            assert!(list.is_protected(Path::new(&format!("{projects}/notes.md"))));
            assert!(list.is_protected(Path::new(&format!("{home}/.claude/.credentials.json"))));
            assert!(list.is_protected(Path::new(&format!("{home}/.claude/settings.json"))));
            assert!(
                !list.is_protected(Path::new(&format!(
                    "{home}/.local/share/claude/versions/2.1.0"
                ))),
                "old versions are not protected"
            );
        }
    }

    const CONDITION_BASE: &str = r#"
        [[rule]]
        id = "x.y"
        category = "other"
        risk = "user_data"
        scope = "global"
        reason_key = "k"
        paths.linux = ["{home}/a/*/*"]
    "#;

    #[test]
    fn parses_and_validates_conditions() {
        let recorded = format!(
            "{CONDITION_BASE}\n[rule.condition]\nkind = \"recorded_path_missing\"\nfield = \"cwd\"\nfiles = \"*.jsonl\"\n"
        );
        let set = RuleSet::from_sources([("a.toml", recorded.as_str())]).unwrap();
        assert_eq!(
            set.all()[0].condition,
            Some(Condition::RecordedPathMissing {
                field: "cwd".into(),
                files: "*.jsonl".into()
            })
        );
        let projects = "scope = \"projects\"\ndir_names = [\"a\"]\nmarkers = [\"b\"]";
        for bad in [
            recorded.replace("\"cwd\"", "\"\""),
            recorded.replace("*.jsonl", "a/*.jsonl"),
            recorded.replace("*.jsonl", ".."),
            recorded.replace("recorded_path_missing", "something_else"),
            format!("{recorded}extra = 1\n"),
            recorded.replace("scope = \"global\"", projects),
        ] {
            assert!(
                RuleSet::from_sources([("a.toml", bad.as_str())]).is_err(),
                "must be refused: {bad}"
            );
        }

        let keep = format!(
            "{CONDITION_BASE}\n[rule.condition]\nkind = \"keep_link_target\"\nkeep_newest = 1\nlinks.linux = [\"{{home}}/bin/tool\"]\n"
        );
        let set = RuleSet::from_sources([("a.toml", keep.as_str())]).unwrap();
        assert!(matches!(
            &set.all()[0].condition,
            Some(Condition::KeepLinkTarget { links, keep_newest: 1 })
                if links.linux == ["{home}/bin/tool"]
        ));
        for bad in [
            keep.replace("links.linux", "links.macos"),
            keep.replace("{home}/bin/tool", "{home}/bin/*"),
            keep.replace("{home}/bin/tool", "{local_app_data}/tool"),
            keep.replace("keep_newest = 1", "keep_newest = 99"),
        ] {
            assert!(
                RuleSet::from_sources([("a.toml", bad.as_str())]).is_err(),
                "must be refused: {bad}"
            );
        }
    }

    #[test]
    fn assistant_rules_use_their_conditions() {
        let set = RuleSet::embedded().unwrap();
        let sessions = set
            .get(&RuleId::new("ai-assistant.sessions-of-deleted-folders").unwrap())
            .unwrap();
        assert_eq!(sessions.risk, Risk::UserData);
        assert_eq!(sessions.min_age_days, Some(7));
        assert!(matches!(
            &sessions.condition,
            Some(Condition::RecordedPathMissing { field, .. }) if field == "cwd"
        ));
        let versions = set
            .get(&RuleId::new("ai-assistant.old-cli-versions").unwrap())
            .unwrap();
        assert_eq!(versions.risk, Risk::Redownload);
        assert!(matches!(
            &versions.condition,
            Some(Condition::KeepLinkTarget { keep_newest: 1, .. })
        ));
        for os in Os::ALL {
            assert!(sessions.applies_to(os) && versions.applies_to(os), "{os}");
        }
    }
}
