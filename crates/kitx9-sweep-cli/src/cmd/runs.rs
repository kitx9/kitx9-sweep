//! `kitx9-sweep runs` and `kitx9-sweep runs show <id>` handler and formatting.

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::RunsView;
use kitx9_sweep_core::{
    ApprovedBy, ExitCode, Lang, RunId, RunOutcome, TicketSkipReason, TicketState, Timestamp,
};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary, SkippedRun};

use crate::cli::RunsCommand;
use crate::commands::engine_error;
use crate::output;

pub fn run(engine: &Engine, action: Option<&RunsCommand>, lang: Lang, json: bool) -> ExitCode {
    match action {
        None => match engine.list_runs_report() {
            Ok(listing) => {
                if json {
                    output::print_json(&RunsView::new(listing.runs, listing.skipped));
                } else {
                    print!("{}", render_list(&listing.runs, lang));
                    print!("{}", render_skipped(&listing.skipped, lang));
                }
                ExitCode::Success
            }
            Err(e) => engine_error(lang, &e),
        },
        Some(RunsCommand::Show { run_id }) => match engine.show_run(&RunId(run_id.clone())) {
            Ok(detail) => {
                if json {
                    output::print_json(&detail);
                } else {
                    print!("{}", render_detail(&detail, lang));
                }
                ExitCode::Success
            }
            Err(e) => engine_error(lang, &e),
        },
    }
}

/// One line per run file that could not be read.
pub fn render_skipped(skipped: &[SkippedRun], lang: Lang) -> String {
    skipped
        .iter()
        .map(|s| format!("{}\n", format(lang, "runs.skipped", &[("file", &s.file)])))
        .collect()
}

pub fn render_list(runs: &[RunSummary], lang: Lang) -> String {
    if runs.is_empty() {
        return format!("{}\n", text(lang, "runs.empty"));
    }
    let mut out = String::new();
    for r in runs {
        let time = format_timestamp(r.started_at);
        let short_hash: String = r.plan_hash.as_str().chars().take(12).collect();
        let approved = approved_by_label(r.approved_by.as_ref(), lang);
        let items = r.items.to_string();
        let freed = output::human_size(r.freed);
        let pending = output::human_size(r.pending_trash);
        let undone = text(
            lang,
            if r.undone {
                "runs.undone_yes"
            } else {
                "runs.undone_no"
            },
        );
        out.push_str(&format(
            lang,
            "runs.row",
            &[
                ("id", &r.id.0),
                ("time", &time),
                ("plan_hash", &short_hash),
                ("approved_by", &approved),
                ("items", &items),
                ("freed", &freed),
                ("pending_trash", &pending),
                ("undone", &undone),
            ],
        ));
        out.push('\n');
    }
    out
}

pub fn render_detail(detail: &RunDetail, lang: Lang) -> String {
    let s = &detail.summary;
    let time = format_timestamp(s.started_at);
    let approved = approved_by_label(s.approved_by.as_ref(), lang);
    let undone = text(
        lang,
        if s.undone {
            "runs.undone_yes"
        } else {
            "runs.undone_no"
        },
    );
    let status = text(lang, s.status.label_key());

    let mut out = String::new();
    out.push_str(&format(lang, "runs.detail_id", &[("id", &s.id.0)]));
    out.push('\n');
    out.push_str(&format(lang, "runs.detail_time", &[("time", &time)]));
    out.push('\n');
    out.push_str(&format(
        lang,
        "runs.detail_plan",
        &[("plan_hash", s.plan_hash.as_str())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "runs.detail_approved_by",
        &[("approved_by", &approved)],
    ));
    out.push('\n');
    out.push_str(&format(lang, "runs.detail_status", &[("status", &status)]));
    out.push('\n');
    out.push_str(&format(lang, "runs.detail_undone", &[("undone", &undone)]));
    out.push('\n');
    out.push_str(&format(
        lang,
        "runs.detail_items",
        &[("items", &s.items.to_string())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "runs.detail_freed",
        &[("freed", &output::human_size(s.freed))],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "runs.detail_pending_trash",
        &[("pending_trash", &output::human_size(s.pending_trash))],
    ));
    out.push('\n');

    if !detail.entries.is_empty() {
        out.push_str(&text(lang, "runs.detail_entries_heading"));
        out.push('\n');
        for entry in &detail.entries {
            let line = match &entry.outcome {
                RunOutcome::Trashed { ticket } => {
                    let size = output::human_size(ticket.bytes_reclaimable);
                    let path_size = [("path", entry.path.as_str()), ("size", size.as_str())];
                    match &ticket.state {
                        TicketState::InTrash => format(lang, "runs.entry_trashed", &path_size),
                        TicketState::Restored { .. } => {
                            format(lang, "runs.entry_restored", &path_size)
                        }
                        TicketState::Purged { .. } => format(lang, "runs.entry_purged", &path_size),
                        TicketState::Gone { .. } => {
                            format(lang, "runs.entry_gone", &[("path", &entry.path)])
                        }
                        TicketState::Skipped { reason, .. } => format(
                            lang,
                            "runs.entry_left",
                            &[
                                ("path", &entry.path),
                                ("reason", &ticket_skip_label(lang, *reason)),
                            ],
                        ),
                    }
                }
                RunOutcome::NativeCommandRan { exit_status } => format(
                    lang,
                    "runs.entry_native",
                    &[
                        ("path", &entry.path),
                        ("exit_status", &exit_status.to_string()),
                    ],
                ),
                RunOutcome::Skipped { reason } => format(
                    lang,
                    "runs.entry_skipped",
                    &[
                        ("path", &entry.path),
                        ("reason", &text(lang, reason.message_key())),
                    ],
                ),
                RunOutcome::Failed { code } => format(
                    lang,
                    "runs.entry_failed",
                    &[("path", &entry.path), ("code", code)],
                ),
            };
            out.push_str(&line);
            out.push('\n');
        }
    }
    out
}

fn approved_by_label(by: Option<&ApprovedBy>, lang: Lang) -> String {
    match by {
        Some(v) => String::from(v.clone()),
        None => text(lang, "runs.approved_unknown"),
    }
}

/// Why undo or purge left a trashed entry alone, in words.
pub fn ticket_skip_label(lang: Lang, reason: TicketSkipReason) -> String {
    text(lang, reason.message_key())
}

/// Formats a UTC timestamp in milliseconds since Unix epoch as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_timestamp(ts: Timestamp) -> String {
    let secs = ts.unix_ms().div_euclid(1000);
    let days = secs.div_euclid(86_400);
    let sec_of_day = secs.rem_euclid(86_400);
    let hour = sec_of_day / 3600;
    let minute = (sec_of_day % 3600) / 60;
    let second = sec_of_day % 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_core::{ItemId, PlanHash, RunEntry, RunStatus, TrashTicket};

    #[test]
    fn formats_utc_timestamps() {
        assert_eq!(
            format_timestamp(Timestamp::from_unix_ms(0)),
            "1970-01-01T00:00:00Z"
        );
        assert_eq!(
            format_timestamp(Timestamp::from_unix_ms(1_796_515_200_000)),
            "2026-12-06T00:00:00Z"
        );
    }

    #[test]
    fn renders_list_and_detail() {
        assert_eq!(render_list(&[], Lang::En).trim(), "No runs recorded yet.");
        let summary = RunSummary {
            id: RunId("run-1".into()),
            started_at: Timestamp::from_unix_ms(1_796_515_200_000),
            finished_at: None,
            plan_hash: PlanHash("abcdef1234567890".into()),
            approved_by: Some(ApprovedBy::Tty),
            items: 1,
            freed: 0,
            pending_trash: 2048,
            status: RunStatus::Completed,
            undone: false,
        };
        let skipped = [SkippedRun {
            id: RunId("run-bad".into()),
            file: "/state/runs/run-bad.json".into(),
        }];
        assert_eq!(
            render_skipped(&skipped, Lang::En),
            "Skipped a run file that cannot be read: /state/runs/run-bad.json\n"
        );
        assert!(!render_skipped(&skipped, Lang::Vi).contains("Skipped"));
        let list = render_list(std::slice::from_ref(&summary), Lang::En);
        assert!(list.contains("run-1"));
        assert!(list.contains("2026-12-06T00:00:00Z"));
        assert!(list.contains("by:tty"));
        assert!(list.contains("pending:2.0 KiB"));
        assert!(list.contains("undone:no"));

        let detail = RunDetail::new(
            summary,
            [
                ("/cache/a", TicketState::InTrash),
                (
                    "/cache/b",
                    TicketState::Restored {
                        at: Timestamp::from_unix_ms(1),
                    },
                ),
                (
                    "/cache/c",
                    TicketState::Skipped {
                        at: Timestamp::from_unix_ms(1),
                        reason: TicketSkipReason::IdentityUnknown,
                    },
                ),
            ]
            .into_iter()
            .map(|(path, state)| {
                let mut ticket = TrashTicket::new(
                    path,
                    "/trash/1",
                    Timestamp::from_unix_ms(1_796_515_200_000),
                    2048,
                );
                ticket.state = state;
                RunEntry {
                    item_id: ItemId("i1".into()),
                    path: path.into(),
                    outcome: RunOutcome::Trashed { ticket },
                }
            })
            .collect(),
        );
        let rendered = render_detail(&detail, Lang::En);
        assert!(rendered.contains("Run: run-1"));
        assert!(rendered.contains("Status: Completed"), "{rendered}");
        assert!(rendered.contains("[trashed] /cache/a (2.0 KiB)"));
        assert!(rendered.contains("[restored] /cache/b (2.0 KiB)"));
        assert!(
            rendered.contains("[left in the trash: no file identity was recorded] /cache/c"),
            "{rendered}"
        );
        let vi = render_detail(&detail, Lang::Vi);
        assert!(vi.contains(&text(Lang::Vi, "run_status.completed")), "{vi}");
        assert!(!vi.contains("Status: Completed"), "{vi}");
        assert!(!vi.contains("identity was recorded"), "{vi}");
    }
}
