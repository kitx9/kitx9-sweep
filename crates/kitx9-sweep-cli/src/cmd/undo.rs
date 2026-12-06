//! `kitx9-sweep undo <run-id>` handler and formatting.

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{ExitCode, Lang, RunId};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::undo::{UndoEntry, UndoOutcome, UndoReport};

use crate::commands::engine_error;
use crate::output;

pub fn run(engine: &Engine, run_id: &str, lang: Lang, json: bool) -> ExitCode {
    match engine.undo(&RunId(run_id.to_owned())) {
        Ok(report) => {
            if json {
                output::print_json(&report);
            } else {
                print!("{}", render_undo(&report, lang));
            }
            report.exit_code()
        }
        Err(e) => engine_error(lang, &e),
    }
}

pub fn render_undo(report: &UndoReport, lang: Lang) -> String {
    let mut out = String::new();
    out.push_str(&format(
        lang,
        "undo.heading",
        &[
            ("run_id", &report.run_id.0),
            ("status", &text(lang, report.status.label_key())),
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
    use kitx9_sweep_core::{ItemId, RunStatus, TicketSkipReason};

    #[test]
    fn renders_human_and_json_views() {
        let report = UndoReport {
            schema: kitx9_sweep_core::schema_tag("undo"),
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
        assert!(text.contains("Undo run run-1: Partial"));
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

        let vi = render_undo(&report, Lang::Vi);
        assert!(
            vi.contains(&kitx9_sweep_core::i18n::text(
                Lang::Vi,
                "run_status.partial"
            )),
            "{vi}"
        );
        assert!(!vi.contains("partial"), "{vi}");

        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["schema"], "kitx9-sweep/undo@1");
        assert_eq!(json["status"], "partial");
        assert_eq!(json["entries"][1]["outcome"], "gone");
        assert_eq!(json["entries"][2]["outcome"], "not_undoable");
        assert_eq!(json["entries"][3]["outcome"], "skipped");
        assert_eq!(json["entries"][3]["reason"], "identity_mismatch");
        assert_eq!(json["skipped_count"], 1);
    }
}
