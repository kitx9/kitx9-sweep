//! Scan items: one cleanable location, with honest size figures.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::{Category, Risk, RuleId, Timestamp, schema_tag};

/// Short stable id of an item within a scan, derived from its path.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, JsonSchema,
)]
#[serde(transparent)]
pub struct ItemId(pub String);

impl ItemId {
    /// Derives the id from the absolute path: the first 8 hex chars of
    /// blake3(path). Deterministic across runs and machines.
    pub fn from_path(path: &str) -> Self {
        let hex = blake3::hash(path.as_bytes()).to_hex();
        Self(hex.as_str()[..8].to_owned())
    }
}

/// The three size figures every item reports.
///
/// * `bytes_logical`: sum of file sizes (what most cleaners show).
/// * `bytes_reclaimable`: allocated blocks that deleting the item actually
///   returns, after removing hardlinks still referenced from elsewhere
///   (deduplicated by file identity and link count).
/// * `estimate`: `true` when clones or snapshots may share blocks, so
///   `bytes_reclaimable` is an upper bound.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct Bytes {
    pub bytes_logical: u64,
    pub bytes_reclaimable: u64,
    pub estimate: bool,
}

impl Bytes {
    pub const ZERO: Bytes = Bytes {
        bytes_logical: 0,
        bytes_reclaimable: 0,
        estimate: false,
    };

    /// Adds two figures; the sum is an estimate if either part is.
    pub const fn add(self, other: Bytes) -> Bytes {
        Bytes {
            bytes_logical: self.bytes_logical.saturating_add(other.bytes_logical),
            bytes_reclaimable: self
                .bytes_reclaimable
                .saturating_add(other.bytes_reclaimable),
            estimate: self.estimate || other.estimate,
        }
    }
}

impl std::iter::Sum for Bytes {
    fn sum<I: Iterator<Item = Bytes>>(iter: I) -> Self {
        iter.fold(Bytes::ZERO, Bytes::add)
    }
}

/// A process that holds files under an item (open file or working directory).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct HeldBy {
    pub pid: u32,
    pub name: String,
}

/// Identity of a file system object, recorded at scan time and re-checked
/// right before any action.
///
/// On macOS and Linux `device`/`inode` are `st_dev`/`st_ino`. On Windows they
/// are the volume serial number and the file index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub nlink: u64,
    pub size: u64,
    pub mtime: Timestamp,
}

impl FileIdentity {
    /// Whether `other` is the same object, unchanged: same device and inode
    /// (volume serial and file index on Windows), same size and mtime. The
    /// link count is ignored, since a hard link elsewhere does not change
    /// the object itself.
    pub fn same_object(&self, other: &FileIdentity) -> bool {
        (self.device, self.inode, self.size, self.mtime)
            == (other.device, other.inode, other.size, other.mtime)
    }
}

/// One cleanable location found by a scan.
///
/// Text is stored as message keys (`reason_key`, `cost_key`), never as
/// rendered text, so items and plans are language-neutral and plan hashes do
/// not depend on the display language. Output types in [`crate::output`]
/// render the text.
///
/// Unknown fields are rejected: items are read back from plan files, which
/// are untrusted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: ItemId,
    /// Absolute path as UTF-8. Non-UTF-8 paths are reported as scan warnings
    /// and never become items.
    pub path: String,
    pub category: Category,
    pub risk: Risk,
    pub rule: RuleId,
    #[serde(flatten)]
    pub bytes: Bytes,
    pub reason_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_key: Option<String>,
    #[serde(default)]
    pub held_by: Vec<HeldBy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<FileIdentity>,
    /// Set by the scan when the protected list matches something inside the
    /// item. Such an item is never planned or applied, whatever its risk or
    /// how it was selected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub contains_protected: bool,
    /// Newest modification time (unix ms) of the item and everything under
    /// it. Set for project build folders only, where it tells how long ago
    /// the project was last used.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_ms: Option<i64>,
    /// Whether the item is selected by default for a plan.
    pub selected: bool,
}

/// The latest scan, stored so `plan` and `explain` can reuse it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ScanRecord {
    pub schema: String,
    pub created_at: Timestamp,
    pub items: Vec<Item>,
}

impl ScanRecord {
    pub fn new(created_at: Timestamp, items: Vec<Item>) -> Self {
        Self {
            schema: schema_tag("scan-record"),
            created_at,
            items,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_id_is_deterministic() {
        let a = ItemId::from_path("/Users/me/Library/Caches/pnpm");
        let b = ItemId::from_path("/Users/me/Library/Caches/pnpm");
        assert_eq!(a, b);
        assert_eq!(a.0.len(), 8);
        assert_ne!(a, ItemId::from_path("/Users/me/Library/Caches/go-build"));
    }

    #[test]
    fn bytes_sum_propagates_estimate() {
        let total: Bytes = [
            Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 4,
                estimate: false,
            },
            Bytes {
                bytes_logical: 5,
                bytes_reclaimable: 5,
                estimate: true,
            },
        ]
        .into_iter()
        .sum();
        assert_eq!(
            total,
            Bytes {
                bytes_logical: 15,
                bytes_reclaimable: 9,
                estimate: true
            }
        );
    }
}
