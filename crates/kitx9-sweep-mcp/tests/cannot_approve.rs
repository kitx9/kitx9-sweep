//! The MCP server is an agent surface: it must never be able to approve.
//! It reaches the engine only through use cases (`Engine::ports` is private
//! to the engine), and this test keeps its source from naming the ways an
//! approval could be made: writing one (`save_approval`), building an
//! approver (`Approver`), calling an approving use case (`approve`) or
//! marking one as confirmed in the app (`GuiConfirm`, `with_method`).

use std::fs;
use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read src dir") {
        let entry = entry.expect("dir entry");
        let kind = entry.file_type().expect("file type");
        let path = entry.path();
        // Never follow links.
        if kind.is_dir() {
            rust_files(&path, out);
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn mcp_source_never_names_an_approval_path() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    assert!(!files.is_empty(), "no source files under {}", src.display());
    for file in files {
        let text = fs::read_to_string(&file).expect("read source");
        for banned in [
            "save_approval",
            "Approver",
            "approve_plan",
            ".approve(",
            "approve_with_attempts",
            "GuiConfirm",
            "with_method",
        ] {
            assert!(
                !text.contains(banned),
                "{} names `{banned}`: agent surfaces can never approve",
                file.display()
            );
        }
    }
}
