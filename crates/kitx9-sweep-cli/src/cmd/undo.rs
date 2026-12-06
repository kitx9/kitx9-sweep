//! `kitx9-sweep undo <run-id>` handler and formatting.

use kitx9_sweep_core::i18n::format;
use kitx9_sweep_core::{ExitCode, ItemId, Lang, RunId, RunStatus, TicketSkipReason, schema_tag};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::undo::{UndoEntry, UndoOutcome, UndoReport};
use serde::Serialize;

use crate::commands::engine_error;
use crate::output;

#[derive(Debug, Serialize)]
#[serde(tag = "outcome", rename_all = "kebab-case")]
enum UndoOutcomeView<'a> {
    Restored,
    AlreadyRestored,
    Gone,
    NotUndoable,
    NothingToUndo,
    Skipped { reason: TicketSkipReason },
    Failed { detail: &'a str },
}

#[derive(Debug, Serialize)]
struct UndoEntryView<'a> {
    item_id: &'a ItemId,
    path: &'a str,
    #[serde(flatten)]
    outcome: UndoOutcomeView<'a>,
}

#[derive(Debug, Serialize)]
struct UndoReportView<'a> {
    schema: String,
    run_id: &'a RunId,
    status: RunStatus,
    restored_count: u64,
    gone_count: u64,
    not_undoable_count: u64,
    skipped_count: u64,
    failed_count: u64,
    entries: Vec<UndoEntryView<'a>>,
}

impl<'a> From<&'a UndoReport> for UndoReportView<'a> {
    fn from(report: &'a UndoReport) -> Self {
        let entries = report
            .entries
            .iter()
            .map(|e| UndoEntryView {
                item_id: &e.item_id,
                path: &e.path,
                outcome: match &e.outcome {
                    UndoOutcome::Restored => UndoOutcomeView::Restored,
                    UndoOutcome::AlreadyRestored => UndoOutcomeView::AlreadyRestored,
                    UndoOutcome::Skipped { reason } => UndoOutcomeView::Skipped { reason: *reason },
                    UndoOutcome::Gone => UndoOutcomeView::Gone,
                    UndoOutcome::NotUndoable => UndoOutcomeView::NotUndoable,
                    UndoOutcome::NothingToUndo => UndoOutcomeView::NothingToUndo,
                    UndoOutcome::Failed { detail } => UndoOutcomeView::Failed { detail },
                },
            })
            .collect();
        Self {
            schema: schema_tag("undo"),
            run_id: &report.run_id,
            status: report.status,
            restored_count: report.restored_count,
            gone_count: report.gone_count,
            not_undoable_count: report.not_undoable_count,
            skipped_count: report.skipped_count,
            failed_count: report.failed_count,
            entries,
        }
    }
}

pub fn run(engine: &Engine, run_id: &str, lang: Lang, json: bool) -> ExitCode {
    match engine.undo(&RunId(run_id.to_owned())) {
        Ok(report) => {
            if json {
                output::print_json(&UndoReportView::from(&report));
            } else {
                print!("{}", render_undo(&report, lang));
            }
            report.exit_code()
        }
        Err(e) => engine_error(lang, &e),
    }
}

fn status_str(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Completed => "completed",
        RunStatus::Partial => "partial",
        RunStatus::Failed => "failed",
        RunStatus::Undone => "undone",
    }
}

pub fn render_undo(report: &UndoReport, lang: Lang) -> String {
    let mut out = String::new();
    out.push_str(&format(
        lang,
        "undo.heading",
        &[
            ("run_id", &report.run_id.0),
            ("status", status_str(report.status)),
        ],
    ));
    out.push('\n');
    for entry in &report.entries {
        out.push_str(&render_entry(entry, lang));
        out.push('\n');
    }
    out.push_str(&format(
        lang,
        "undo.summary",
        &[
            ("restored", &report.restored_count.to_string()),
            ("gone", &report.gone_count.to_string()),
            ("not_undoable", &report.not_undoable_count.to_string()),
            ("skipped", &report.skipped_count.to_string()),
            ("failed", &report.failed_count.to_string()),
        ],
    ));
    out.push('\n');
    out
}

fn render_entry(entry: &UndoEntry, lang: Lang) -> String {
    match &entry.outcome {
        UndoOutcome::Restored => format(lang, "undo.entry_restored", &[("path", &entry.path)]),
        UndoOutcome::AlreadyRestored => format(
            lang,
            "undo.entry_already_restored",
            &[("path", &entry.path)],
        ),
        UndoOutcome::Skipped { reason } => format(
            lang,
            "undo.entry_left",
            &[
                ("path", &entry.path),
                ("reason", &super::runs::ticket_skip_label(lang, *reason)),
            ],
        ),
        UndoOutcome::Gone => format(lang, "undo.entry_gone", &[("path", &entry.path)]),
        UndoOutcome::NotUndoable => {
            format(lang, "undo.entry_not_undoable", &[("path", &entry.path)])
        }
        UndoOutcome::NothingToUndo => format(lang, "undo.entry_nothing", &[("path", &entry.path)]),
        UndoOutcome::Failed { detail } => format(
            lang,
            "undo.entry_failed",
            &[("path", &entry.path), ("detail", detail)],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_human_and_json_views() {
        let report = UndoReport {
            run_id: RunId("run-1".into()),
            status: RunStatus::Partial,
            restored_count: 1,
            gone_count: 1,
            not_undoable_count: 1,
            skipped_count: 1,
            failed_count: 0,
            entries: vec![
                UndoEntry {
                    item_id: ItemId("i1".into()),
                    path: "/a".into(),
                    outcome: UndoOutcome::Restored,
                },
                UndoEntry {
                    item_id: ItemId("i2".into()),
                    path: "/b".into(),
                    outcome: UndoOutcome::Gone,
                },
                UndoEntry {
                    item_id: ItemId("i3".into()),
                    path: "/c".into(),
                    outcome: UndoOutcome::NotUndoable,
                },
                UndoEntry {
                    item_id: ItemId("i4".into()),
                    path: "/d".into(),
                    outcome: UndoOutcome::Skipped {
                        reason: TicketSkipReason::IdentityMismatch,
                    },
                },
            ],
        };
        let text = render_undo(&report, Lang::En);
        assert!(text.contains("Undo run run-1: partial"));
        assert!(text.contains("[restored] /a"));
        assert!(text.contains("[gone] /b"));
        assert!(text.contains("[not undoable] /c"));
        assert!(
            text.contains(
                "[left in the trash: the item there now is not the one kitx9-sweep moved] /d"
            ),
            "{text}"
        );
        assert!(text.contains("left in the trash: 1"), "{text}");

        let json = serde_json::to_value(UndoReportView::from(&report)).unwrap();
        assert_eq!(json["schema"], "kitx9-sweep/undo@1");
        assert_eq!(json["status"], "partial");
        assert_eq!(json["entries"][1]["outcome"], "gone");
        assert_eq!(json["entries"][2]["outcome"], "not-undoable");
        assert_eq!(json["entries"][3]["outcome"], "skipped");
        assert_eq!(json["entries"][3]["reason"], "identity-mismatch");
        assert_eq!(json["skipped_count"], 1);
    }
}
