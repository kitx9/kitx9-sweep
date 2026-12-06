//! The one place a `<plan-hash|file>` command-line argument becomes a plan:
//! `approve`, `apply` and `agent status` all load their target here, so
//! they all apply the same rules.
//!
//! * A link (symlink, junction) is refused, never followed.
//! * Only regular files are read, and only up to [`MAX_PLAN_FILE_BYTES`].
//! * A plan hash is exactly 64 lowercase hex characters; no case folding.

use std::fs;
use std::io::{self, Read};
use std::path::Path;

use kitx9_sweep_core::{Plan, PlanHash};
use kitx9_sweep_engine::{EngineError, PortError};

/// Plan files larger than this are refused unread.
pub const MAX_PLAN_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// What the user named on the command line.
#[derive(Debug)]
pub enum Target {
    /// A plan already in the state store.
    Hash(PlanHash),
    /// A plan read from a file.
    Plan(Box<Plan>),
}

/// A full plan hash: 64 lowercase hex characters.
pub fn is_plan_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An existing path is a plan file; otherwise the argument must be a full
/// plan hash. Links are never followed.
pub fn load_plan_target(target: impl AsRef<Path>) -> Result<Target, EngineError> {
    let path = target.as_ref();
    let shown = path.display().to_string();
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(EngineError::InvalidPlan(format!(
                    "refusing to follow link {shown}"
                )));
            }
            if !meta.is_file() {
                return Err(EngineError::InvalidPlan(format!("{shown} is not a file")));
            }
            read_plan(path, &shown).map(|p| Target::Plan(Box::new(p)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => match path.to_str() {
            Some(s) if is_plan_hash(s) => Ok(Target::Hash(PlanHash(s.to_owned()))),
            _ => Err(EngineError::Port(PortError::NotFound(shown))),
        },
        Err(e) => Err(io_error(&shown, &e)),
    }
}

fn read_plan(path: &Path, shown: &str) -> Result<Plan, EngineError> {
    let file = fs::File::open(path).map_err(|e| io_error(shown, &e))?;
    let mut bytes = Vec::new();
    file.take(MAX_PLAN_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error(shown, &e))?;
    if bytes.len() as u64 > MAX_PLAN_FILE_BYTES {
        return Err(EngineError::InvalidPlan(format!("{shown} is too large")));
    }
    serde_json::from_slice(&bytes).map_err(|e| EngineError::InvalidPlan(e.to_string()))
}

fn io_error(shown: &str, e: &io::Error) -> EngineError {
    let detail = format!("{shown}: {e}");
    EngineError::Port(if e.kind() == io::ErrorKind::PermissionDenied {
        PortError::PermissionDenied(detail)
    } else {
        PortError::Io(detail)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("kitx9-plan-file-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn hashes_are_lowercase_64_hex() {
        let h = "ab".repeat(32);
        assert!(matches!(load_plan_target(&h), Ok(Target::Hash(x)) if x.0 == h));
        assert!(!is_plan_hash(&"AB".repeat(32)));
        assert!(!is_plan_hash("abcd"));
        assert!(matches!(
            load_plan_target("AB".repeat(32)),
            Err(EngineError::Port(PortError::NotFound(_)))
        ));
        assert!(matches!(
            load_plan_target("/nonexistent/kitx9-sweep/plan.json"),
            Err(EngineError::Port(PortError::NotFound(_)))
        ));
    }

    #[test]
    fn refuses_directories_and_oversized_files() {
        let dir = tmp("size");
        assert!(matches!(
            load_plan_target(&dir),
            Err(EngineError::InvalidPlan(_))
        ));
        let big = dir.join("big.json");
        let f = fs::File::create(&big).unwrap();
        f.set_len(MAX_PLAN_FILE_BYTES + 1).unwrap();
        let Err(EngineError::InvalidPlan(m)) = load_plan_target(&big) else {
            panic!("expected refusal");
        };
        assert!(m.contains("too large"), "{m}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn refuses_links() {
        let dir = tmp("link");
        let real = dir.join("plan.json");
        fs::write(&real, "{}").unwrap();
        let link = dir.join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let Err(EngineError::InvalidPlan(m)) = load_plan_target(&link) else {
            panic!("expected refusal");
        };
        assert!(m.contains("refusing to follow link"), "{m}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
