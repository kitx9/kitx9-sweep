//! Printing JSON and human-readable output.

use kit9_sweep_core::output::ErrorView;
use kit9_sweep_core::{ErrorCode, ExitCode, Lang};
use serde::Serialize;

/// Prints a JSON document on stdout.
pub fn print_json<T: Serialize>(value: &T) {
    match serde_json::to_string_pretty(value) {
        Ok(s) => println!("{s}"),
        Err(e) => eprintln!("failed to serialize output: {e}"),
    }
}

/// Prints a JSON error on stdout and returns its exit code. Errors are JSON
/// on every surface so scripts and agents can parse them.
pub fn error(lang: Lang, code: ErrorCode, args: &[(&str, &str)]) -> ExitCode {
    let view = ErrorView::new(lang, code, args);
    print_json(&view);
    code.exit_code()
}

pub fn not_implemented(lang: Lang, command: &str) -> ExitCode {
    error(lang, ErrorCode::NotImplemented, &[("command", command)])
}
