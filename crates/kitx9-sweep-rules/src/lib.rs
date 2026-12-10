//! Cleanup rules and the hard protected list, embedded in the binary.
//!
//! Rules are TOML files under `rules/`, compiled in with `include_str!`. Each
//! rule declares paths per OS (`paths.macos`, `paths.windows`,
//! `paths.linux`) using variables such as `{home}` or `{local_app_data}`; the
//! platform crate supplies the variable values. This crate does no I/O.

pub mod format;
pub mod glob;
pub mod protected;
pub mod vars;

pub use format::{Condition, MAX_KEEP_NEWEST, NativeCommand, OsPaths, RuleDef, RuleSet, Scope};
pub use protected::{ProtectedList, ProtectedMatch};
pub use vars::{PathVars, Var};

/// Errors from parsing or validating rules.
#[derive(Debug, thiserror::Error)]
pub enum RulesError {
    #[error("{file}: {message}")]
    Parse { file: String, message: String },
    #[error("rule `{rule}`: {message}")]
    Invalid { rule: String, message: String },
    #[error("template `{template}`: {message}")]
    Template { template: String, message: String },
}

/// Embedded rule files: (file name, contents).
pub const EMBEDDED_RULES: &[(&str, &str)] = &[
    ("xcode.toml", include_str!("../rules/xcode.toml")),
    ("simulators.toml", include_str!("../rules/simulators.toml")),
    (
        "package-manager.toml",
        include_str!("../rules/package-manager.toml"),
    ),
    ("node.toml", include_str!("../rules/node.toml")),
    ("python.toml", include_str!("../rules/python.toml")),
    ("go.toml", include_str!("../rules/go.toml")),
    ("web-cache.toml", include_str!("../rules/web-cache.toml")),
    ("rust.toml", include_str!("../rules/rust.toml")),
    ("java.toml", include_str!("../rules/java.toml")),
    ("containers.toml", include_str!("../rules/containers.toml")),
    (
        "browser-automation.toml",
        include_str!("../rules/browser-automation.toml"),
    ),
    ("app-cache.toml", include_str!("../rules/app-cache.toml")),
    (
        "system-cache.toml",
        include_str!("../rules/system-cache.toml"),
    ),
    ("logs.toml", include_str!("../rules/logs.toml")),
    ("temp.toml", include_str!("../rules/temp.toml")),
    (
        "project-build.toml",
        include_str!("../rules/project-build.toml"),
    ),
    ("downloads.toml", include_str!("../rules/downloads.toml")),
    (
        "ai-assistant.toml",
        include_str!("../rules/ai-assistant.toml"),
    ),
];

/// The embedded protected list source.
pub const EMBEDDED_PROTECTED: &str = include_str!("../rules/protected.toml");
