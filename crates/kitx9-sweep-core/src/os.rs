//! Operating system identifiers. Core and the engine never detect the host
//! OS; the platform crate reports it and rules select paths by it.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Macos,
    Windows,
    Linux,
}

impl Os {
    pub const ALL: [Os; 3] = [Os::Macos, Os::Windows, Os::Linux];

    pub const fn as_str(self) -> &'static str {
        match self {
            Os::Macos => "macos",
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }

    /// Whether paths on this OS compare equal ignoring ASCII case. The
    /// default file systems of macOS and Windows are case-insensitive; Linux
    /// is case-sensitive. Every path comparison and glob match uses this.
    pub const fn case_insensitive(self) -> bool {
        matches!(self, Os::Macos | Os::Windows)
    }
}

impl std::fmt::Display for Os {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}
