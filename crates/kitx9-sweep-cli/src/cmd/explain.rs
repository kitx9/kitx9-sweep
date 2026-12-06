//! `explain <id|path>`: which rule matched, the risk, and why the item is or
//! is not in a plan.

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::{ExplainView, ItemView, ReasonView};
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang, PlanHash, schema_tag};
use kitx9_sweep_engine::usecases::plan::Explanation;
use kitx9_sweep_engine::{Engine, EngineError, PortError};

use crate::output::{self, human_size};

pub fn run(engine: &Engine, target: &str, lang: Lang, json: bool) -> ExitCode {
    let explanation = match engine.explain(target) {
        Ok(e) => e,
        Err(EngineError::Port(PortError::NotFound(_))) => {
            let detail = format!("{target}: {}", text(lang, "explain.unknown_path"));
            return output::error(lang, ErrorCode::NotFound, &[("detail", &detail)]);
        }
        Err(e) => {
            return output::error(
                lang,
                e.code(),
                &[("command", "explain"), ("detail", &e.to_string())],
            );
        }
    };
    if json {
        output::print_json(&view(&explanation, lang));
    } else {
        print!("{}", render(&explanation, lang));
    }
    ExitCode::Success
}

pub fn view(e: &Explanation, lang: Lang) -> ExplainView {
    ExplainView {
        schema: schema_tag("explain"),
        path: e.path.clone(),
        item: e.item.as_ref().map(|i| ItemView::render(i, lang)),
        rule: e.item.as_ref().map(|i| i.rule.clone()),
        risk: e.item.as_ref().map(|i| i.risk),
        in_plan: e.plan_hash.is_some(),
        plan_hash: e.plan_hash.clone(),
        reasons: e
            .reasons
            .iter()
            .map(|r| ReasonView {
                code: r.code().to_owned(),
                message: text(lang, r.message_key()),
            })
            .collect(),
    }
}

pub fn render(e: &Explanation, lang: Lang) -> String {
    let mut out = String::new();
    let line = |out: &mut String, key: &str, args: &[(&str, &str)]| {
        out.push_str(&format(lang, key, args));
        out.push('\n');
    };
    line(&mut out, "explain.path", &[("path", &e.path)]);
    if let Some(item) = &e.item {
        line(&mut out, "explain.rule", &[("rule", item.rule.as_str())]);
        line(
            &mut out,
            "explain.risk",
            &[("risk", &text(lang, &item.risk.label_key()))],
        );
        line(
            &mut out,
            "explain.size",
            &[("size", &human_size(item.bytes.bytes_reclaimable))],
        );
        out.push_str(&format!("  {}\n", text(lang, &item.reason_key)));
    }
    match &e.plan_hash {
        Some(PlanHash(hash)) => line(&mut out, "explain.in_plan", &[("hash", hash)]),
        None => {
            out.push_str(&text(lang, "explain.not_in_plan"));
            out.push('\n');
            for r in &e.reasons {
                line(
                    &mut out,
                    "explain.reason_line",
                    &[("message", &text(lang, r.message_key()))],
                );
            }
        }
    }
    out
}
