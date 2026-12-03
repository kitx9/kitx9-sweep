//! Command dispatch. Each command calls the engine; M0 use cases are stubs,
//! so most commands print a `not_implemented` JSON error and exit 1.

use kit9_sweep_core::i18n::{self, LangSource, format, text};
use kit9_sweep_core::output::DoctorView;
use kit9_sweep_core::{ErrorCode, ExitCode, Lang, RunId, SCHEMA_VERSION, schema_tag};
use kit9_sweep_engine::EngineError;
use kit9_sweep_engine::usecases::purge::PurgeRequest;
use kit9_sweep_engine::usecases::scan::{ScanRequest, ScanScope};

use crate::cli::{AgentCommand, Cli, Command, PolicyCommand, ScanArgs, Scope};
use crate::output;

pub fn run(cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    let engine = match kit9_sweep_platform::engine() {
        Ok(e) => e,
        Err(e) => return output::error(lang, ErrorCode::Internal, &[("detail", &e.to_string())]),
    };
    let result: Result<(), EngineError> = match &cli.command {
        Command::Scan(args) => engine.scan(&scan_request(args)).map(|items| {
            output::print_scan(&items, lang, cli.json);
        }),
        Command::Agent {
            action: AgentCommand::Scan(args),
        } => engine.scan(&scan_request(args)).map(|items| {
            output::print_scan(&items, lang, true);
        }),
        Command::Undo { run_id } => engine.undo(&RunId(run_id.clone())).map(drop),
        Command::Purge { purge_now } => engine
            .purge(&PurgeRequest {
                now: *purge_now,
                ..PurgeRequest::default()
            })
            .map(drop),
        Command::Policy {
            action: PolicyCommand::Uninstall,
        } => engine.policy_uninstall(),
        Command::Doctor => return doctor(cli, lang, source),
        Command::Mcp => {
            let server = kit9_sweep_mcp::McpServer::new(engine);
            return match server.serve_stdio() {
                Ok(()) => ExitCode::Success,
                Err(_) => output::not_implemented(lang, "mcp"),
            };
        }
        other => return output::not_implemented(lang, &command_name(other)),
    };
    match result {
        Ok(()) => ExitCode::Success,
        Err(e) => engine_error(lang, &e),
    }
}

fn scan_request(args: &ScanArgs) -> ScanRequest {
    ScanRequest {
        scope: match args.scope {
            Scope::Global => ScanScope::Global,
            Scope::Projects => ScanScope::Projects,
            Scope::All => ScanScope::All,
        },
        roots: args.roots.clone(),
    }
}

fn engine_error(lang: Lang, e: &EngineError) -> ExitCode {
    let detail = e.to_string();
    let command = match e {
        EngineError::NotImplemented(name) => *name,
        _ => "",
    };
    output::error(lang, e.code(), &[("command", command), ("detail", &detail)])
}

fn command_name(command: &Command) -> String {
    match command {
        Command::Scan(_) => "scan".into(),
        Command::Plan(_) => "plan".into(),
        Command::Explain { .. } => "explain".into(),
        Command::Approve { .. } => "approve".into(),
        Command::Apply(_) => "apply".into(),
        Command::Runs => "runs".into(),
        Command::Undo { .. } => "undo".into(),
        Command::Purge { .. } => "purge".into(),
        Command::Policy { action } => format!(
            "policy {}",
            match action {
                PolicyCommand::Check => "check",
                PolicyCommand::Approve => "approve",
                PolicyCommand::Run => "run",
                PolicyCommand::Install => "install",
                PolicyCommand::Uninstall => "uninstall",
            }
        ),
        Command::Doctor => "doctor".into(),
        Command::Emergency => "emergency".into(),
        #[cfg(feature = "tui")]
        Command::Tui => "tui".into(),
        Command::Mcp => "mcp".into(),
        Command::Agent { action } => format!(
            "agent {}",
            match action {
                AgentCommand::Scan(_) => "scan",
                AgentCommand::Plan(_) => "plan",
                AgentCommand::Apply(_) => "apply",
                AgentCommand::Status => "status",
            }
        ),
    }
}

fn doctor(cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    let view = DoctorView {
        schema: schema_tag("doctor"),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        os: kit9_sweep_platform::CURRENT_OS,
        lang,
        lang_source: source,
        state_dir: kit9_sweep_platform::state_dir().display().to_string(),
        config_dir: kit9_sweep_platform::config_dir().display().to_string(),
        schema_version: SCHEMA_VERSION,
    };
    if cli.json {
        output::print_json(&view);
        return ExitCode::Success;
    }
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
    println!("{}", i18n::text(lang, "doctor.checks_pending"));
    ExitCode::Success
}
