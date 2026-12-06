//! `plan` and `agent plan`: build a plan from the latest scan, store it, and
//! print it with the code a human retypes to approve it.

use std::fs;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::PlanView;
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang, PlanAction, Risk};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::plan::{PlanOutcome, PlanRequest};

use crate::cli::PlanArgs;
use crate::output::{self, human_size};

/// Parses a size such as `50GB`, `100MiB`, `2.5G` or a bare byte count.
/// `KB`/`MB`/`GB`/`TB` are decimal; `KiB`/`MiB`/`GiB`/`TiB` binary; a bare
/// `K`/`M`/`G`/`T` is decimal.
pub fn parse_size(s: &str) -> Result<u64, String> {
    let s = s.trim();
    let split = s.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(s.len());
    let (num, unit) = s.split_at(split);
    let n: f64 = num
        .trim()
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| format!("invalid size `{s}`"))?;
    let mult: f64 = match unit.to_ascii_lowercase().as_str() {
        "" | "b" => 1.0,
        "k" | "kb" => 1e3,
        "m" | "mb" => 1e6,
        "g" | "gb" => 1e9,
        "t" | "tb" => 1e12,
        "kib" => 1024.0,
        "mib" => 1_048_576.0,
        "gib" => 1_073_741_824.0,
        "tib" => 1_099_511_627_776.0,
        _ => return Err(format!("invalid size `{s}`")),
    };
    Ok((n * mult) as u64)
}

/// Parses an age such as `14d`, `2w` or a bare number of days.
pub fn parse_age_days(s: &str) -> Result<u32, String> {
    let s = s.trim();
    let (num, mult) = match s.chars().last() {
        Some('d' | 'D') => (&s[..s.len() - 1], 1),
        Some('w' | 'W') => (&s[..s.len() - 1], 7),
        _ => (s, 1),
    };
    num.trim()
        .parse::<u32>()
        .ok()
        .and_then(|n| n.checked_mul(mult))
        .ok_or_else(|| format!("invalid age `{s}` (examples: 14d, 2w)"))
}

pub fn request(args: &PlanArgs) -> Result<PlanRequest, String> {
    let mut risks = Vec::new();
    for r in &args.risks {
        for part in r.split(',') {
            risks.push(part.trim().parse::<Risk>()?);
        }
    }
    Ok(PlanRequest {
        free_bytes: args.free.as_deref().map(parse_size).transpose()?,
        risks,
        min_size: args.min_size.as_deref().map(parse_size).transpose()?,
        older_than_days: args.older_than.as_deref().map(parse_age_days).transpose()?,
        ..PlanRequest::default()
    })
}

/// Runs `plan`. `json` is forced on for `agent plan`.
pub fn run(engine: &Engine, args: &PlanArgs, lang: Lang, json: bool) -> ExitCode {
    let request = match request(args) {
        Ok(r) => r,
        Err(detail) => {
            return output::error(lang, ErrorCode::InvalidArguments, &[("detail", &detail)]);
        }
    };
    let outcome = match engine.plan(&request) {
        Ok(o) => o,
        Err(e) => {
            return output::error(
                lang,
                e.code(),
                &[("command", "plan"), ("detail", &e.to_string())],
            );
        }
    };
    let mut file = None;
    if let Some(path) = &args.output {
        let written = serde_json::to_vec_pretty(&outcome.plan)
            .map_err(|e| e.to_string())
            .and_then(|mut b| {
                b.push(b'\n');
                fs::write(path, b).map_err(|e| format!("{}: {e}", path.display()))
            });
        if let Err(detail) = written {
            return output::error(lang, ErrorCode::Internal, &[("detail", &detail)]);
        }
        file = Some(path.display().to_string());
    }
    if json {
        let mut view = PlanView::render(&outcome.plan, outcome.shortfall, lang);
        view.file = file;
        output::print_json(&view);
    } else {
        print!("{}", render(&outcome, file.as_deref(), lang));
    }
    ExitCode::Success
}

/// Renders the human plan report.
pub fn render(outcome: &PlanOutcome, file: Option<&str>, lang: Lang) -> String {
    let plan = &outcome.plan;
    let mut out = String::new();
    if plan.items.is_empty() {
        out.push_str(&text(lang, "plan.empty"));
        out.push('\n');
        if let Some(short) = outcome.shortfall {
            out.push_str(&format(
                lang,
                "plan.shortfall",
                &[("size", &human_size(short))],
            ));
            out.push('\n');
        }
        return out;
    }
    let code = plan.plan_hash.confirmation_code();
    out.push_str(&format(lang, "plan.heading", &[("code", &code)]));
    out.push('\n');
    for p in &plan.items {
        let item = &p.item;
        let mut marks = match &p.action {
            PlanAction::Trash => text(lang, "plan.action_trash"),
            PlanAction::NativeCommand { program, args } => {
                let command = std::iter::once(program.as_str())
                    .chain(args.iter().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" ");
                let mut m = format(lang, "plan.action_native", &[("command", &command)]);
                m.push_str(&text(lang, "plan.not_undoable"));
                m
            }
        };
        if item.bytes.estimate {
            marks.push_str(&text(lang, "scan.mark_estimate"));
        }
        out.push_str(&format(
            lang,
            "plan.item",
            &[
                ("size", &human_size(item.bytes.bytes_reclaimable)),
                ("risk", &text(lang, &item.risk.label_key())),
                ("path", &item.path),
                ("marks", &marks),
            ],
        ));
        out.push('\n');
        out.push_str(&format!("      {}\n", text(lang, &item.reason_key)));
        if let Some(cost) = item.cost_key.as_deref() {
            out.push_str(&format!("      {}\n", text(lang, cost)));
        }
    }
    out.push('\n');
    out.push_str(&format(
        lang,
        "plan.totals",
        &[("items", &plan.totals.items.to_string())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "plan.total_reclaimable",
        &[("size", &human_size(plan.totals.bytes.bytes_reclaimable))],
    ));
    out.push('\n');
    if plan.totals.bytes.estimate {
        out.push_str(&text(lang, "scan.estimate_note"));
        out.push('\n');
    }
    if let Some(short) = outcome.shortfall {
        out.push_str(&format(
            lang,
            "plan.shortfall",
            &[("size", &human_size(short))],
        ));
        out.push('\n');
    }
    out.push_str(&format(
        lang,
        "plan.hash",
        &[("hash", plan.plan_hash.as_str())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "plan.expires",
        &[("at", &plan.expires_at.unix_ms().to_string())],
    ));
    out.push('\n');
    match file {
        Some(path) => {
            out.push_str(&format(lang, "plan.file", &[("path", path)]));
            out.push('\n');
        }
        None => {
            out.push_str(&text(lang, "plan.saved"));
            out.push('\n');
        }
    }
    out.push_str(&format(lang, "plan.confirm", &[("code", &code)]));
    out.push('\n');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kitx9_sweep_core::{Bytes, Category, Item, ItemId, Os, PlanItem, RuleId, Timestamp};
    use kitx9_sweep_engine::usecases::plan::PlanOutcome;

    #[test]
    fn parses_sizes_and_ages() {
        assert_eq!(parse_size("50GB").unwrap(), 50_000_000_000);
        assert_eq!(parse_size("100MiB").unwrap(), 104_857_600);
        assert_eq!(parse_size("1.5k").unwrap(), 1500);
        assert_eq!(parse_size("42").unwrap(), 42);
        assert!(parse_size("fast").is_err());
        assert!(parse_size("-1GB").is_err());
        assert!(parse_size("5XB").is_err());
        assert_eq!(parse_age_days("14d").unwrap(), 14);
        assert_eq!(parse_age_days("2w").unwrap(), 14);
        assert_eq!(parse_age_days("3").unwrap(), 3);
        assert!(parse_age_days("soon").is_err());
        assert!(parse_age_days("-1d").is_err());
    }

    #[test]
    fn builds_requests_from_args() {
        let args = PlanArgs {
            free: Some("1GB".into()),
            risks: vec!["regenerable,user-data".into(), "redownload".into()],
            min_size: Some("10MB".into()),
            older_than: Some("7d".into()),
            output: None,
        };
        let r = request(&args).unwrap();
        assert_eq!(r.free_bytes, Some(1_000_000_000));
        assert_eq!(
            r.risks,
            [Risk::Regenerable, Risk::UserData, Risk::Redownload]
        );
        assert_eq!((r.min_size, r.older_than_days), (Some(10_000_000), Some(7)));
        let bad = PlanArgs {
            risks: vec!["nope".into()],
            ..args
        };
        assert!(request(&bad).is_err());
    }

    fn outcome(shortfall: Option<u64>) -> PlanOutcome {
        let item = Item {
            id: ItemId::from_path("/a"),
            path: "/a".into(),
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 4096,
                bytes_reclaimable: 2048,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            identity: None,
            selected: true,
        };
        let plan = kitx9_sweep_core::Plan::new(
            Os::Linux,
            Timestamp::from_unix_ms(0),
            vec![
                PlanItem {
                    item: item.clone(),
                    action: PlanAction::Trash,
                },
                PlanItem {
                    item,
                    action: PlanAction::NativeCommand {
                        program: "go".into(),
                        args: vec!["clean".into(), "-cache".into()],
                    },
                },
            ],
        );
        PlanOutcome {
            plan,
            shortfall,
            saved: true,
        }
    }

    #[test]
    fn human_output_lists_items_totals_and_code() {
        let o = outcome(Some(1024));
        let text = render(&o, None, Lang::En);
        let code = o.plan.plan_hash.confirmation_code();
        assert!(text.contains(&format!("Plan {code}")), "{text}");
        assert!(text.contains("[to trash]") && text.contains("[runs go clean -cache]"));
        assert!(text.contains("cannot be undone"));
        assert!(text.contains("Items: 2") && text.contains("Reclaimable: 4.0 KiB"));
        assert!(text.contains("Shortfall: the plan frees 1.0 KiB less"));
        assert!(text.contains(&format!("type the code {code}")));
        let with_file = render(&o, Some("p.json"), Lang::En);
        assert!(with_file.contains("Plan file: p.json"));
    }
}
