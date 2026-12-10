//! "Largest inside": what a "Check first" item holds, for the Details pane.
//! The walk and its limits are the engine's (`Engine::largest_inside`); this
//! only shapes the answer for the window.

use kitx9_sweep_core::output::ErrorView;
use kitx9_sweep_core::{ErrorCode, Lang};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::inside::InsideLimits;
use serde::Serialize;

use crate::commands::map_engine_error;

/// A file or folder directly inside the item.
#[derive(Debug, Serialize)]
pub struct InsideEntryView {
    /// The full path, for "Show in Finder".
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct LargestInsideView {
    /// Largest first.
    pub entries: Vec<InsideEntryView>,
    /// `false` when the walk stopped early: the sizes are "at least".
    pub complete: bool,
}

/// The largest files and folders inside the "Check first" item at `path` of
/// the latest scan. Any other path is refused. Reads only.
pub(crate) fn largest_inside_inner(
    engine: &Engine,
    lang: Lang,
    path: &str,
) -> Result<LargestInsideView, ErrorView> {
    let found = engine
        .largest_inside(path, InsideLimits::default())
        .map_err(|e| map_engine_error(lang, &e))?
        .ok_or_else(|| ErrorView::new(lang, ErrorCode::NotFound, &[("detail", path)]))?;
    Ok(LargestInsideView {
        entries: found
            .entries
            .into_iter()
            .map(|entry| InsideEntryView {
                name: entry
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                path: entry.path.to_string_lossy().into_owned(),
                is_dir: entry.is_dir,
                bytes: entry.bytes,
            })
            .collect(),
        complete: found.complete,
    })
}

#[cfg(test)]
mod tests {
    use kitx9_sweep_engine::testing::FakeWorld;

    use super::*;
    use crate::commands::scan_inner;
    use crate::reveal::path_exists_inner;

    const ARCHIVES: &str = "/Users/u/Library/Developer/Xcode/Archives";

    #[test]
    fn names_what_a_check_first_item_holds_and_lets_it_be_revealed() {
        let world = FakeWorld::macos();
        world.fs.add_file(format!("{ARCHIVES}/2026-01/app"), 8192);
        world.fs.add_file(format!("{ARCHIVES}/notes.txt"), 4096);
        let engine = &world.engine;
        scan_inner(engine, Lang::En).expect("scan");

        let found = largest_inside_inner(engine, Lang::En, ARCHIVES).expect("walk");
        let names: Vec<(&str, bool, u64)> = found
            .entries
            .iter()
            .map(|e| (e.name.as_str(), e.is_dir, e.bytes))
            .collect();
        assert_eq!(names, [("2026-01", true, 8192), ("notes.txt", false, 4096)]);
        assert!(found.complete);

        // Each listed entry is a path "Show in Finder" accepts; deeper ones
        // are not.
        for entry in &found.entries {
            path_exists_inner(engine, Lang::En, &entry.path, None).expect("a listed path");
        }
        let err = path_exists_inner(engine, Lang::En, &format!("{ARCHIVES}/2026-01/app"), None)
            .expect_err("not listed");
        assert_eq!(err.code, ErrorCode::NotFound);
    }

    #[test]
    fn refuses_any_other_path() {
        let world = FakeWorld::macos();
        world.fs.add_file(format!("{ARCHIVES}/notes.txt"), 4096);
        let err = largest_inside_inner(&world.engine, Lang::En, ARCHIVES)
            .expect_err("nothing is known before a scan");
        assert_eq!(err.code, ErrorCode::NotFound);
        scan_inner(&world.engine, Lang::En).expect("scan");
        let err = largest_inside_inner(&world.engine, Lang::En, "/Users/u/Library")
            .expect_err("a path outside the scan");
        assert_eq!(err.code, ErrorCode::NotFound);
    }
}
