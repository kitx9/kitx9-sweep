//! Printing JSON and human-readable output.

use std::collections::BTreeMap;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::{ErrorView, ScanView};
use kitx9_sweep_core::{
    Category, ErrorCode, ExitCode, Item, Lang, PendingApproval, PlanHash, Timestamp, Totals,
};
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

/// Prints the `pending@1` document and returns exit 75: the one body for
/// "this plan waits for a human approval".
pub fn pending_approval(plan_hash: PlanHash) -> ExitCode {
    print_json(&PendingApproval::new(plan_hash));
    ExitCode::ApprovalPending
}

pub fn not_implemented(lang: Lang, command: &str) -> ExitCode {
    error(lang, ErrorCode::NotImplemented, &[("command", command)])
}

/// Formats a byte count in binary units, e.g. `1.5 GiB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// The time from `now` to `until` in words, e.g. `23 h 59 min`, `5 min` or
/// `<1 min`: the one duration formatter, backed by the `duration.*` keys.
pub fn duration(lang: Lang, now: Timestamp, until: Timestamp) -> String {
    let minutes = (until.unix_ms() - now.unix_ms()).max(0) / 60_000;
    match minutes {
        0 => text(lang, "duration.under_min"),
        1..=59 => format(lang, "duration.mins", &[("mins", &minutes.to_string())]),
        _ => format(
            lang,
            "duration.hours_mins",
            &[
                ("hours", &(minutes / 60).to_string()),
                ("mins", &(minutes % 60).to_string()),
            ],
        ),
    }
}

/// Formats `ts` as local date and time plus its distance from `now`, e.g.
/// `2026-12-07 09:12 (in 23 h)`. `offset_secs` is the local UTC offset.
pub fn format_when(ts: Timestamp, now: Timestamp, offset_secs: i64, lang: Lang) -> String {
    let local = ts.plus_ms(offset_secs.saturating_mul(1000));
    // `YYYY-MM-DDTHH:MM:SSZ` -> `YYYY-MM-DD HH:MM`.
    let date = crate::cmd::runs::format_timestamp(local)[..16].replace('T', " ");
    format(
        lang,
        "time.when",
        &[("date", &date), ("relative", &relative(ts, now, lang))],
    )
}

/// `in 23 h`, `5 min ago`, `now`: the distance from `now` to `ts`.
fn relative(ts: Timestamp, now: Timestamp, lang: Lang) -> String {
    let delta_secs = (ts.unix_ms().saturating_sub(now.unix_ms())) / 1000;
    let future = delta_secs >= 0;
    let secs = delta_secs.unsigned_abs();
    if secs < 60 {
        return text(lang, "time.now");
    }
    let (unit, n) = if secs < 3600 {
        ("minutes", secs / 60)
    } else if secs < 48 * 3600 {
        ("hours", secs / 3600)
    } else {
        ("days", secs / 86_400)
    };
    let key = format!("time.{}_{unit}", if future { "in" } else { "ago" });
    format(lang, &key, &[("n", &n.to_string())])
}

/// Prints the scan report: one JSON document, or a table grouped by category.
pub fn print_scan(items: &[Item], lang: Lang, json: bool) {
    if json {
        print_json(&ScanView::render(items, lang));
        return;
    }
    print!("{}", render_scan(items, lang));
}

/// Renders the human scan table.
pub fn render_scan(items: &[Item], lang: Lang) -> String {
    if items.is_empty() {
        return format!("{}\n", text(lang, "scan.empty"));
    }
    let mut groups: BTreeMap<Category, Vec<&Item>> = BTreeMap::new();
    for item in items {
        groups.entry(item.category).or_default().push(item);
    }
    let mut out = String::new();
    for (category, group) in groups {
        let label = text(lang, &category.label_key());
        let count = group.len().to_string();
        out.push_str(&format(
            lang,
            "scan.category",
            &[("category", &label), ("count", &count)],
        ));
        out.push('\n');
        for item in group {
            let mut marks = text(
                lang,
                if item.selected {
                    "scan.mark_selected"
                } else {
                    "scan.mark_not_selected"
                },
            );
            for h in &item.held_by {
                marks.push_str(&format(
                    lang,
                    "scan.mark_held",
                    &[("name", &h.name), ("pid", &h.pid.to_string())],
                ));
            }
            if item.bytes.estimate {
                marks.push_str(&text(lang, "scan.mark_estimate"));
            }
            let size = human_size(item.bytes.bytes_reclaimable);
            out.push_str(&format(
                lang,
                "scan.item",
                &[
                    ("size", &size),
                    ("risk", &text(lang, &item.risk.label_key())),
                    ("path", &item.path),
                    ("marks", &marks),
                ],
            ));
            out.push('\n');
            if !item.selected
                && item.held_by.is_empty()
                && let Some(cost) = item.cost_key.as_deref().filter(|k| k.starts_with("scan."))
            {
                out.push_str(&format!("      {}\n", text(lang, cost)));
            }
        }
    }
    let totals = Totals::of(items);
    out.push('\n');
    out.push_str(&format(
        lang,
        "scan.totals",
        &[("items", &totals.items.to_string())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "scan.total_logical",
        &[("size", &human_size(totals.bytes.bytes_logical))],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "scan.total_reclaimable",
        &[("size", &human_size(totals.bytes.bytes_reclaimable))],
    ));
    out.push('\n');
    if totals.bytes.estimate {
        out.push_str(&text(lang, "scan.estimate_note"));
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_come_from_keys_in_both_languages() {
        let now = Timestamp::from_unix_ms(1_796_515_200_000);
        let in_mins = |m: i64| now.plus_ms(m * 60_000);
        assert_eq!(duration(Lang::En, now, in_mins(0)), "<1 min");
        assert_eq!(duration(Lang::En, now, in_mins(5)), "5 min");
        assert_eq!(duration(Lang::En, now, in_mins(125)), "2 h 5 min");
        assert_eq!(duration(Lang::En, in_mins(9), now), "<1 min");
        assert_ne!(duration(Lang::Vi, now, in_mins(125)), "2 h 5 min");
    }

    #[test]
    fn when_shows_local_time_and_relative_distance() {
        let now = Timestamp::from_unix_ms(1_796_515_200_000); // 2026-12-06 00:00 UTC
        let hours = |h: i64| now.plus_hours(h);
        // UTC+7: 23 h ahead is 2026-12-06 23:00 UTC = 2026-12-07 06:00 local.
        assert_eq!(
            format_when(hours(23), now, 7 * 3600, Lang::En),
            "2026-12-07 06:00 (in 23 h)"
        );
        assert_eq!(
            format_when(hours(-2), now, -5 * 3600, Lang::En),
            "2026-12-05 17:00 (2 h ago)"
        );
        assert_eq!(
            format_when(now.plus_ms(90_000), now, 0, Lang::En),
            "2026-12-06 00:01 (in 1 min)"
        );
        assert_eq!(
            format_when(now.plus_ms(10_000), now, 0, Lang::En),
            "2026-12-06 00:00 (now)"
        );
        assert_eq!(
            format_when(hours(72), now, 0, Lang::En),
            "2026-12-09 00:00 (in 3 d)"
        );
        let vi = format_when(hours(23), now, 0, Lang::Vi);
        assert!(vi.starts_with("2026-12-06 23:00 ("), "{vi}");
        assert_ne!(vi, format_when(hours(23), now, 0, Lang::En));
    }

    #[test]
    fn human_size_uses_binary_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1536), "1.5 KiB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }
}
