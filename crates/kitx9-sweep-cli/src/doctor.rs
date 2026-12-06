//! `kitx9-sweep doctor` output. The checks live in the engine
//! ([`kitx9_sweep_engine::Engine::doctor`]).

use kitx9_sweep_core::i18n::{LangSource, format, text};
use kitx9_sweep_core::output::DoctorView;
use kitx9_sweep_core::{ExitCode, Lang};
use kitx9_sweep_engine::Engine;

use crate::cli::Cli;
use crate::output;

pub fn run(engine: &Engine, cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    let view = engine.doctor(lang, source);
    let exit_code = view.exit_code();

    if cli.json {
        output::print_json(&view);
        return exit_code;
    }

    print_human(&view, lang, source);
    exit_code
}

fn print_human(view: &DoctorView, lang: Lang, source: LangSource) {
    let lang_name = text(lang, &format!("lang.{}", lang.code()));
    let source_name = text(lang, &source.label_key());
    println!("{}", text(lang, "doctor.title"));
    println!(
        "{}",
        format(lang, "doctor.version", &[("version", &view.version)])
    );
    println!("{}", format(lang, "doctor.os", &[("os", view.os.as_str())]));
    println!(
        "{}",
        format(
            lang,
            "doctor.lang",
            &[("lang", &lang_name), ("source", &source_name)]
        )
    );
    println!(
        "{}",
        format(lang, "doctor.state_dir", &[("path", &view.state_dir)])
    );
    println!(
        "{}",
        format(lang, "doctor.config_dir", &[("path", &view.config_dir)])
    );
    println!("{}", text(lang, "doctor.checks_heading"));
    for check in &view.checks {
        let status = text(lang, &check.status.label_key());
        println!(
            "{}",
            format(
                lang,
                "doctor.check_line",
                &[
                    ("status", &status),
                    ("code", check.code.code()),
                    ("message", &check.message),
                ]
            )
        );
        if let Some(ref remediation) = check.remediation {
            println!(
                "{}",
                format(
                    lang,
                    "doctor.check_remediation",
                    &[("remediation", remediation)]
                )
            );
        }
    }
}
