//! `explain <id|path>`: which rule matched, the risk, and why the item is or
//! is not in a plan.

use kitx9_sweep_core::i18n::text;
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang};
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
    let view = explanation.view(lang);
    if json {
        output::print_json(&view);
    } else {
        print!("{}", view.render(lang));
    }
    ExitCode::Success
}
