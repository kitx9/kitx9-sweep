//! Printing JSON and human-readable output.

use std::collections::BTreeMap;

use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::{ErrorView, Excluded, ScanView};
use kitx9_sweep_core::{
    Category, ErrorCode, ExitCode, Item, Lang, PendingApproval, PlanAction, Totals,
};
use kitx9_sweep_engine::EngineError;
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
pub fn pending_approval(doc: &PendingApproval) -> ExitCode {
    print_json(doc);
    ExitCode::ApprovalPending
}

pub fn not_implemented(lang: Lang, command: &str) -> ExitCode {
    error(lang, ErrorCode::NotImplemented, &[("command", command)])
}

/// Prints an engine error as `error@3` JSON (or the `pending@1` document
/// for a plan waiting on approval) and returns its exit code. The one place
/// the CLI maps engine errors to output.
pub fn engine_error(lang: Lang, e: &EngineError) -> ExitCode {
    if let Some(doc) = e.pending(lang) {
        return pending_approval(&doc);
    }
    let view = e.view(lang);
    print_json(&view);
    e.exit_code()
}

/// Prints the scan report: one JSON document, or a table grouped by category.
pub fn print_scan(
    items: &[Item],
    excluded: &[Option<Excluded>],
    actions: &[PlanAction],
    lang: Lang,
    json: bool,
) {
    if json {
        print_json(&ScanView::render(items, excluded, actions, lang));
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
            let size = display::size(item.bytes.bytes_reclaimable);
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
        &[("size", &display::size(totals.bytes.bytes_logical))],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "scan.total_reclaimable",
        &[("size", &display::size(totals.bytes.bytes_reclaimable))],
    ));
    out.push('\n');
    if totals.bytes.estimate {
        out.push_str(&text(lang, "scan.estimate_note"));
        out.push('\n');
    }
    out
}
