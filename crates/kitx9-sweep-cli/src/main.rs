//! `kitx9-sweep`: the single binary for humans, scripts, agents and the
//! scheduled policy runner. There is no daemon.

use kitx9_sweep_cli::cli;

mod cmd;
mod commands;
mod doctor;
mod lang;
mod output;
mod plan_file;
#[cfg(feature = "tui")]
mod tui;

use std::ffi::OsString;
use std::process::ExitCode as ProcessExit;

use clap::FromArgMatches;
use clap::error::ErrorKind;
use kitx9_sweep_core::ExitCode;

fn main() -> ProcessExit {
    let args: Vec<OsString> = std::env::args_os().collect();
    // Pick the language before parsing so `--help` is localized too.
    let early_lang = lang::resolve_early(&args);
    let matches = match cli::command(early_lang).try_get_matches_from(&args) {
        Ok(m) => m,
        Err(e) => {
            let code = match e.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => ExitCode::Success,
                _ => ExitCode::Usage,
            };
            let _ = e.print();
            return code.into();
        }
    };
    let cli = match cli::Cli::from_arg_matches(&matches) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::Usage.into();
        }
    };
    let (lang, source) = lang::resolve(cli.lang);
    commands::run(&cli, lang, source).into()
}
