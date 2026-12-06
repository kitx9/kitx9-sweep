//! `kitx9-sweep purge [--purge-now]` handler and formatting.

use std::io::IsTerminal;
use std::path::Path;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{ExitCode, Lang, schema_tag};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::purge::{DEFAULT_RETENTION_HOURS, PurgeReport, PurgeRequest};
use serde::Serialize;

use crate::commands::engine_error;
use crate::lang;
use crate::output;

#[derive(Debug, Serialize)]
struct PurgeReportView {
    schema: String,
    purged_items: u64,
    freed_bytes: u64,
    skipped_young: u64,
    skipped_identity: u64,
    gone: u64,
}

impl From<&PurgeReport> for PurgeReportView {
    fn from(r: &PurgeReport) -> Self {
        Self {
            schema: schema_tag("purge"),
            purged_items: r.purged_items,
            freed_bytes: r.freed_bytes,
            skipped_young: r.skipped_young,
            skipped_identity: r.skipped_identity,
            gone: r.gone,
        }
    }
}

pub fn run(engine: &Engine, purge_now: bool, lang: Lang, json: bool) -> ExitCode {
    let retention_hours = config_retention_hours(&lang::config_path());
    let is_tty = std::io::stdin().is_terminal();
    let request = PurgeRequest {
        retention_hours,
        now: purge_now,
        is_tty,
    };
    match engine.purge(&request) {
        Ok(report) => {
            if json {
                output::print_json(&PurgeReportView::from(&report));
            } else {
                print!("{}", render_purge(&report, lang));
            }
            ExitCode::Success
        }
        Err(e) => engine_error(lang, &e),
    }
}

/// Reads `purge_retention_hours` (or `[purge] retention_hours`) from `config.toml`,
/// falling back to [`DEFAULT_RETENTION_HOURS`] when unset or invalid.
fn config_retention_hours(path: &Path) -> i64 {
    let Ok(src) = std::fs::read_to_string(path) else {
        return DEFAULT_RETENTION_HOURS;
    };
    parse_retention_hours(&src)
}

fn parse_retention_hours(src: &str) -> i64 {
    let Ok(table) = toml::from_str::<toml::Table>(src) else {
        return DEFAULT_RETENTION_HOURS;
    };
    let value = table
        .get("purge")
        .and_then(|v| v.as_table())
        .and_then(|t| t.get("retention_hours"))
        .or_else(|| table.get("purge_retention_hours"));
    match value.and_then(|v| v.as_integer()) {
        Some(h) if h >= 0 => h,
        _ => DEFAULT_RETENTION_HOURS,
    }
}

pub fn render_purge(report: &PurgeReport, lang: Lang) -> String {
    let mut out = String::new();
    if report.purged_items == 0 {
        out.push_str(&text(lang, "purge.nothing"));
        out.push('\n');
    } else {
        out.push_str(&format(
            lang,
            "purge.summary",
            &[
                ("items", &report.purged_items.to_string()),
                ("bytes", &output::human_size(report.freed_bytes)),
            ],
        ));
        out.push('\n');
    }
    if report.skipped_young > 0 {
        out.push_str(&format(
            lang,
            "purge.skipped_young",
            &[("count", &report.skipped_young.to_string())],
        ));
        out.push('\n');
    }
    if report.skipped_identity > 0 {
        out.push_str(&format(
            lang,
            "purge.skipped_identity",
            &[("count", &report.skipped_identity.to_string())],
        ));
        out.push('\n');
    }
    if report.gone > 0 {
        out.push_str(&format(
            lang,
            "purge.gone",
            &[("count", &report.gone.to_string())],
        ));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_retention_hours_from_config() {
        assert_eq!(parse_retention_hours(""), DEFAULT_RETENTION_HOURS);
        assert_eq!(parse_retention_hours("purge_retention_hours = 48\n"), 48);
        assert_eq!(parse_retention_hours("[purge]\nretention_hours = 24\n"), 24);
        assert_eq!(
            parse_retention_hours("purge_retention_hours = -5\n"),
            DEFAULT_RETENTION_HOURS
        );
        assert_eq!(
            parse_retention_hours("not valid toml = ="),
            DEFAULT_RETENTION_HOURS
        );
    }

    #[test]
    fn renders_purge_report() {
        let empty = PurgeReport {
            purged_items: 0,
            freed_bytes: 0,
            skipped_young: 2,
            skipped_identity: 1,
            gone: 0,
        };
        let text = render_purge(&empty, Lang::En);
        assert!(text.contains("No trashed items are eligible to purge."));
        assert!(text.contains("Skipped 2 item(s)"));
        assert!(text.contains("Left 1 item(s) in the trash"), "{text}");
        assert!(!text.contains("no longer in the trash"), "{text}");

        let purged = PurgeReport {
            purged_items: 3,
            freed_bytes: 4096,
            ..PurgeReport::default()
        };
        let text = render_purge(&purged, Lang::En);
        assert!(text.contains("Purged 3 item(s), freed 4.0 KiB."));
    }
}
