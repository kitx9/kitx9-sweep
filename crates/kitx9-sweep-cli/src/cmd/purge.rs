//! `kitx9-sweep purge [--purge-now]` handler and formatting.

use std::io::IsTerminal;

use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format_plural, text};
use kitx9_sweep_core::{ExitCode, Lang};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::purge::{PurgeReport, PurgeRequest};

use crate::output;

pub fn run(engine: &Engine, purge_now: bool, lang: Lang, json: bool) -> ExitCode {
    // The engine refuses an immediate purge (the flag, or a configured
    // retention below the default) unless a human is at the terminal: both
    // stdin and stdout, as for `approve`.
    let is_tty = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    let config = kitx9_sweep_platform::load_config();
    let request = PurgeRequest::from_config(&config, purge_now, is_tty);
    match engine.purge(&request) {
        Ok(report) => {
            if json {
                output::print_json(&report);
            } else {
                print!("{}", render_purge(&report, lang));
            }
            ExitCode::Success
        }
        Err(e) => output::engine_error(lang, &e),
    }
}

pub fn render_purge(report: &PurgeReport, lang: Lang) -> String {
    let mut out = String::new();
    if report.purged_items == 0 {
        out.push_str(&text(lang, "purge.nothing"));
        out.push('\n');
    } else {
        out.push_str(&format_plural(
            lang,
            "purge.summary",
            report.purged_items,
            &[
                ("items", &report.purged_items.to_string()),
                ("bytes", &display::size(report.freed_bytes)),
            ],
        ));
        out.push('\n');
    }
    if report.skipped_young > 0 {
        out.push_str(&format_plural(
            lang,
            "purge.skipped_young",
            report.skipped_young,
            &[("count", &report.skipped_young.to_string())],
        ));
        out.push('\n');
    }
    if report.skipped_identity > 0 {
        out.push_str(&format_plural(
            lang,
            "purge.skipped_identity",
            report.skipped_identity,
            &[("count", &report.skipped_identity.to_string())],
        ));
        out.push('\n');
    }
    if report.gone > 0 {
        out.push_str(&format_plural(
            lang,
            "purge.gone",
            report.gone,
            &[("count", &report.gone.to_string())],
        ));
        out.push('\n');
    }
    out.push_str(&super::runs::render_skipped(&report.skipped_runs, lang));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_purge_report() {
        let empty = PurgeReport {
            purged_items: 0,
            freed_bytes: 0,
            skipped_young: 2,
            skipped_identity: 1,
            gone: 0,
            ..PurgeReport::default()
        };
        let text = render_purge(&empty, Lang::En);
        assert!(text.contains("No trashed items are eligible to purge."));
        assert!(text.contains("Skipped 2 items"));
        assert!(text.contains("Left 1 item in the trash"), "{text}");
        assert!(!text.contains("no longer in the trash"), "{text}");

        let purged = PurgeReport {
            purged_items: 3,
            freed_bytes: 4096,
            ..PurgeReport::default()
        };
        let text = render_purge(&purged, Lang::En);
        assert!(text.contains("Purged 3 items, freed 4.0 KiB."));
    }
}
