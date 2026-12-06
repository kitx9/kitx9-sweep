//! Printing JSON and human-readable output.

use std::collections::BTreeMap;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::{ErrorView, ScanView};
use kitx9_sweep_core::{Category, ErrorCode, ExitCode, Item, Lang, Totals};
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
            if !item.selected && item.held_by.is_empty() {
                if let Some(cost) = item.cost_key.as_deref().filter(|k| k.starts_with("scan.")) {
                    out.push_str(&format!("      {}\n", text(lang, cost)));
                }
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
    fn human_size_uses_binary_units() {
        assert_eq!(human_size(0), "0 B");
        assert_eq!(human_size(1023), "1023 B");
        assert_eq!(human_size(1536), "1.5 KiB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }
}
