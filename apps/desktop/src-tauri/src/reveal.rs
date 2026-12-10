//! "Show in Finder / Explorer / folder": check that a path still exists and
//! show it in the system file manager.
//!
//! The window can only ask about paths this app itself reported: an item of
//! the latest scan, something "Largest inside" lists for such an item, or a
//! path recorded in one run (its original place and its place in the Trash).
//! Anything else is refused, so a compromised page cannot
//! use this to probe or open arbitrary paths. The file manager is opened with
//! the opener plugin's `reveal_item_in_dir`; the plugin's own window commands
//! are not granted to the page.

use std::path::{Path, PathBuf};

use kitx9_sweep_core::output::ErrorView;
use kitx9_sweep_core::{ErrorCode, Lang, RunId, RunOutcome};
use kitx9_sweep_engine::Engine;

use crate::commands::map_engine_error;

/// Whether `path` is one this app reported: an item of the latest scan (or
/// something directly inside a "Check first" one) when `run_id` is `None`,
/// otherwise a path recorded in that run.
fn is_known(
    engine: &Engine,
    lang: Lang,
    path: &str,
    run_id: Option<&str>,
) -> Result<bool, ErrorView> {
    match run_id {
        None => {
            let is_item = engine
                .latest_scan()
                .map_err(|e| map_engine_error(lang, &e))?
                .is_some_and(|record| record.items.iter().any(|item| item.path == path));
            Ok(is_item
                || engine
                    .is_inside_check_first_item(path)
                    .map_err(|e| map_engine_error(lang, &e))?)
        }
        Some(run_id) => {
            let detail = engine
                .show_run(&RunId(run_id.to_owned()))
                .map_err(|e| map_engine_error(lang, &e))?;
            Ok(detail.entries.iter().any(|entry| {
                entry.path == path
                    || matches!(
                        &entry.outcome,
                        RunOutcome::Trashed { ticket }
                            if ticket.original_path == path || ticket.trash_path == path
                    )
            }))
        }
    }
}

fn checked(
    engine: &Engine,
    lang: Lang,
    path: &str,
    run_id: Option<&str>,
) -> Result<PathBuf, ErrorView> {
    if is_known(engine, lang, path, run_id)? {
        return Ok(Path::new(path).to_path_buf());
    }
    Err(ErrorView::new(
        lang,
        ErrorCode::NotFound,
        &[("detail", path)],
    ))
}

/// Whether a known path is still on disk.
pub(crate) fn path_exists_inner(
    engine: &Engine,
    lang: Lang,
    path: &str,
    run_id: Option<&str>,
) -> Result<bool, ErrorView> {
    // `try_exists` errors (no permission) count as "not there": the
    // button stays off rather than opening something that cannot be shown.
    Ok(checked(engine, lang, path, run_id)?
        .try_exists()
        .unwrap_or(false))
}

/// The path to hand to the file manager: known, and still on disk.
pub(crate) fn reveal_target(
    engine: &Engine,
    lang: Lang,
    path: &str,
    run_id: Option<&str>,
) -> Result<PathBuf, ErrorView> {
    let target = checked(engine, lang, path, run_id)?;
    if target.try_exists().unwrap_or(false) {
        Ok(target)
    } else {
        Err(ErrorView::new(
            lang,
            ErrorCode::NotFound,
            &[("detail", path)],
        ))
    }
}

/// Shows `target` in the system file manager.
pub(crate) fn reveal(lang: Lang, target: &Path) -> Result<(), ErrorView> {
    tauri_plugin_opener::reveal_item_in_dir(target)
        .map_err(|e| ErrorView::new(lang, ErrorCode::Internal, &[("detail", &e.to_string())]))
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_core::Os;
    use kitx9_sweep_engine::testing::FakeWorld;
    use kitx9_sweep_rules::{PathVars, RuleSet, Var};

    use super::*;
    use crate::commands::scan_inner;

    fn world() -> (FakeWorld, Engine) {
        let src = r#"
[[rule]]
id = "go.build-cache"
category = "go"
risk = "regenerable"
scope = "global"
reason_key = "rule.go.build-cache.reason"
paths.linux = ["{cache}/go-build"]
"#;
        let rules = RuleSet::from_sources([("test.toml", src)]).expect("valid test rules");
        let vars = PathVars::new(Os::Linux)
            .with(Var::Home, "/home/u")
            .with(Var::Cache, "/home/u/.cache")
            .with(Var::Config, "/home/u/.config")
            .with(Var::Data, "/home/u/.local/share")
            .with(Var::Temp, "/tmp");
        let world = FakeWorld::with(vars, rules);
        world.fs.add_dir("/home/u/.cache/go-build");
        world.fs.add_file("/home/u/.cache/go-build/a.obj", 4096);
        let engine = world.engine.clone();
        (world, engine)
    }

    #[test]
    fn refuses_a_path_the_scan_did_not_report() {
        let (_world, engine) = world();
        // No scan stored yet: nothing is known.
        let err = path_exists_inner(&engine, Lang::En, "/home/u/.cache/go-build", None)
            .expect_err("unknown before a scan");
        assert_eq!(err.code, ErrorCode::NotFound);

        scan_inner(&engine, Lang::En).expect("scan");
        let err = path_exists_inner(&engine, Lang::En, "/etc/passwd", None)
            .expect_err("a path outside the scan");
        assert_eq!(err.code, ErrorCode::NotFound);
        let err = reveal_target(&engine, Lang::En, "/home/u/.cache", None)
            .expect_err("a parent of an item is not an item");
        assert_eq!(err.code, ErrorCode::NotFound);
    }

    #[test]
    fn accepts_an_item_path_of_the_latest_scan() {
        let (_world, engine) = world();
        let scanned = scan_inner(&engine, Lang::En).expect("scan");
        let path = scanned.items[0].path.clone();
        assert!(is_known(&engine, Lang::En, &path, None).expect("lookup"));
    }

    #[test]
    fn refuses_a_run_that_does_not_exist() {
        let (_world, engine) = world();
        let err = path_exists_inner(&engine, Lang::En, "/home/u/x", Some("no-such-run"))
            .expect_err("unknown run");
        assert_eq!(err.code, ErrorCode::NotFound);
    }
}
