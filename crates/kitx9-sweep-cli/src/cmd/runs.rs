//! `kitx9-sweep runs` and `kitx9-sweep runs show <id>` handler and formatting.

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::run::SkipReason;
use kitx9_sweep_core::{
    ApprovedBy, ExitCode, Lang, PlanHash, RunEntry, RunId, RunOutcome, RunStatus, TicketSkipReason,
    TicketState, Timestamp, schema_tag,
};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::runs::{RunDetail, RunSummary};
use serde::Serialize;

use crate::cli::RunsCommand;
use crate::commands::engine_error;
use crate::output;

#[derive(Debug, Serialize)]
struct RunSummaryView<'a> {
    id: &'a RunId,
    started_at: Timestamp,
    #[serde(skip_serializing_if = "Option::is_none")]
    finished_at: Option<Timestamp>,
    plan_hash: &'a PlanHash,
    #[serde(skip_serializing_if = "Option::is_none")]
    approved_by: Option<&'a ApprovedBy>,
    items: u64,
    freed: u64,
    pending_trash: u64,
    status: RunStatus,
    undone: bool,
}

impl<'a> From<&'a RunSummary> for RunSummaryView<'a> {
    fn from(s: &'a RunSummary) -> Self {
        Self {
            id: &s.id,
            started_at: s.started_at,
            finished_at: s.finished_at,
            plan_hash: &s.plan_hash,
            approved_by: s.approved_by.as_ref(),
            items: s.items,
            freed: s.freed,
            pending_trash: s.pending_trash,
            status: s.status,
            undone: s.undone,
        }
    }
}

#[derive(Debug, Serialize)]
struct RunsListView<'a> {
    schema: String,
    runs: Vec<RunSummaryView<'a>>,
}

#[derive(Debug, Serialize)]
struct RunDetailView<'a> {
    schema: String,
    #[serde(flatten)]
    summary: RunSummaryView<'a>,
    entries: &'a [RunEntry],
}

pub fn run(engine: &Engine, action: Option<&RunsCommand>, lang: Lang, json: bool) -> ExitCode {
    match action {
        None => match engine.list_runs() {
            Ok(runs) => {
                if json {
                    let view = RunsListView {
                        schema: schema_tag("runs"),
                        runs: runs.iter().map(RunSummaryView::from).collect(),
                    };
                    output::print_json(&view);
                } else {
                    print!("{}", render_list(&runs, lang));
                }
                ExitCode::Success
            }
            Err(e) => engine_error(lang, &e),
        },
        Some(RunsCommand::Show { run_id }) => match engine.show_run(&RunId(run_id.clone())) {
            Ok(detail) => {
                if json {
                    let view = RunDetailView {
                        schema: schema_tag("run-detail"),
                        summary: RunSummaryView::from(&detail.summary),
                        entries: &detail.entries,
                    };
                    output::print_json(&view);
                } else {
                    print!("{}", render_detail(&detail, lang));
                }
                ExitCode::Success
            }
            Err(e) => engine_error(lang, &e),
        },
    }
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
    let status = match s.status {
        RunStatus::Completed => "completed",
        RunStatus::Partial => "partial",
        RunStatus::Failed => "failed",
        RunStatus::Undone => "undone",
    };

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
    out.push_str(&format(lang, "runs.detail_status", &[("status", status)]));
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
                    &[("path", &entry.path), ("reason", skip_reason_str(reason))],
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
    text(
        lang,
        match reason {
            TicketSkipReason::IdentityMismatch => "ticket_skip.identity_mismatch",
            TicketSkipReason::IdentityUnknown => "ticket_skip.identity_unknown",
            TicketSkipReason::IdentityUnreadable => "ticket_skip.identity_unreadable",
        },
    )
}

fn skip_reason_str(reason: &SkipReason) -> &'static str {
    match reason {
        SkipReason::Missing => "missing",
        SkipReason::Changed => "changed",
        SkipReason::Held => "held",
        SkipReason::Protected => "protected",
        SkipReason::Link => "link",
    }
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
    use kitx9_sweep_core::{ItemId, TrashTicket};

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
        let list = render_list(std::slice::from_ref(&summary), Lang::En);
        assert!(list.contains("run-1"));
        assert!(list.contains("2026-12-06T00:00:00Z"));
        assert!(list.contains("by:tty"));
        assert!(list.contains("pending:2.0 KiB"));
        assert!(list.contains("undone:no"));

        let detail = RunDetail {
            summary,
            entries: [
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
        };
        let rendered = render_detail(&detail, Lang::En);
        assert!(rendered.contains("Run: run-1"));
        assert!(rendered.contains("[trashed] /cache/a (2.0 KiB)"));
        assert!(rendered.contains("[restored] /cache/b (2.0 KiB)"));
        assert!(
            rendered.contains("[left in the trash: no file identity was recorded] /cache/c"),
            "{rendered}"
        );
    }
}
