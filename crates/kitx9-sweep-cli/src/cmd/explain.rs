//! `explain <id|path>`: which rule matched, the risk, and why the item is or
//! is not in a plan.

use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::output::ExplainView;
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang};
use kitx9_sweep_engine::usecases::plan::Explanation;
use kitx9_sweep_engine::{Engine, EngineError, PortError};

use crate::output;

pub fn run(engine: &Engine, target: &str, lang: Lang, json: bool) -> ExitCode {
    let explanation = match engine.explain(target) {
        Ok(e) => e,
        Err(EngineError::Port(PortError::NotFound(_))) => {
            let detail = format!("{target}: {}", text(lang, "explain.unknown_path"));
            return output::error(lang, ErrorCode::NotFound, &[("detail", &detail)]);
        }
        Err(e) => return output::engine_error(lang, &e),
    };
    if json {
        output::print_json(&view(&explanation, lang));
    } else {
        print!("{}", view(&explanation, lang).render(lang));
    }
    ExitCode::Success
}

pub fn view(e: &Explanation, lang: Lang) -> ExplainView {
    let reasons: Vec<(&str, &str)> = e
        .reasons
        .iter()
        .map(|r| (r.code(), r.message_key()))
        .collect();
    ExplainView::new(
        &e.path,
        e.item.as_ref(),
        e.plan_hash.clone(),
        &reasons,
        lang,
    )
}
