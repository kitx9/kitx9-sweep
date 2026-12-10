//! Item categories, used for grouping in every surface.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Xcode,
    Node,
    Rust,
    Go,
    Python,
    Java,
    PackageManager,
    Containers,
    Simulators,
    Browser,
    AppCache,
    SystemCache,
    Logs,
    Temp,
    ProjectBuild,
    Downloads,
    // Leftovers of AI coding assistants: old sessions, old CLI versions.
    AiAssistant,
    LargeOld,
    Other,
}

impl Category {
    pub const ALL: [Category; 19] = [
        Category::Xcode,
        Category::Node,
        Category::Rust,
        Category::Go,
        Category::Python,
        Category::Java,
        Category::PackageManager,
        Category::Containers,
        Category::Simulators,
        Category::Browser,
        Category::AppCache,
        Category::SystemCache,
        Category::Logs,
        Category::Temp,
        Category::ProjectBuild,
        Category::Downloads,
        Category::AiAssistant,
        Category::LargeOld,
        Category::Other,
    ];

    /// Stable code used in JSON and in message keys.
    pub fn code(self) -> String {
        serde_json::to_value(self)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default()
    }

    /// Message key for the human-readable label.
    pub fn label_key(self) -> String {
        format!("category.{}", self.code())
    }

    /// Name of the group icon in the desktop icon set. Categories without
    /// their own icon use `folder`.
    pub fn icon(self) -> &'static str {
        match self {
            Category::AiAssistant => "assistant",
            _ => "folder",
        }
    }

    /// Message key of the one-line, plain-language note for the group.
    pub fn note_key(self) -> String {
        format!("category_note.{}", self.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assistant_category_has_its_code_and_icon() {
        assert_eq!(Category::AiAssistant.code(), "ai_assistant");
        assert_eq!(Category::AiAssistant.label_key(), "category.ai_assistant");
        assert_eq!(Category::AiAssistant.icon(), "assistant");
        assert_eq!(Category::Logs.icon(), "folder");
        assert!(Category::ALL.contains(&Category::AiAssistant));
    }
}
