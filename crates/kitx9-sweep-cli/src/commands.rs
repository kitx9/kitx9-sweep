//! Command dispatch. Each command calls the engine; commands whose use case is
//! still a stub print a `not_implemented` JSON error and exit 1.

use kitx9_sweep_core::i18n::LangSource;
use kitx9_sweep_core::{ErrorCode, ExitCode, Lang};
use kitx9_sweep_engine::EngineError;
use kitx9_sweep_engine::usecases::scan::{ScanRequest, ScanScope};

use crate::cli::{AgentCommand, Cli, Command, PolicyCommand, ScanArgs, Scope};
use crate::cmd;
use crate::output;

pub fn run(cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    let engine = match kitx9_sweep_platform::engine() {
        Ok(e) => e,
        Err(e) => return output::error(lang, ErrorCode::Internal, &[("detail", &e.to_string())]),
    };
    let result: Result<(), EngineError> = match &cli.command {
        Command::Scan(args) => engine.scan_and_save(&scan_request(args)).map(|items| {
            output::print_scan(&items, lang, cli.json);
        }),
        Command::Agent {
            action: AgentCommand::Scan(args),
        } => engine.scan_and_save(&scan_request(args)).map(|items| {
            output::print_scan(&items, lang, true);
        }),
        Command::Plan(args) => return cmd::plan::run(&engine, args, lang, cli.json),
        Command::Agent {
            action: AgentCommand::Plan(args),
        } => return cmd::plan::run(&engine, args, lang, true),
        Command::Explain { target } => return cmd::explain::run(&engine, target, lang, cli.json),
        Command::Runs { action } => {
            return crate::cmd::runs::run(&engine, action.as_ref(), lang, cli.json);
        }
        Command::Undo { run_id } => return crate::cmd::undo::run(&engine, run_id, lang, cli.json),
        Command::Purge { purge_now } => {
            return crate::cmd::purge::run(&engine, *purge_now, lang, cli.json);
        }
        Command::Policy {
            action: PolicyCommand::Uninstall,
        } => engine.policy_uninstall(),
        Command::Apply(args) => return crate::cmd::apply::run(&engine, args, lang, cli.json),
        Command::Agent {
            action: AgentCommand::Apply(args),
        } => return crate::cmd::apply::run(&engine, args, lang, true),
        Command::Agent {
            action: AgentCommand::Status(args),
        } => return crate::cmd::status::run(&engine, args, lang),
        Command::Approve { target } => {
            return crate::cmd::approve::run(&engine, target, lang, cli.json);
        }
        Command::Doctor => return doctor(cli, lang, source),
        Command::Mcp => {
            let server = kitx9_sweep_mcp::McpServer::new(engine);
            return match server.serve_stdio() {
                Ok(()) => ExitCode::Success,
                Err(_) => output::not_implemented(lang, "mcp"),
            };
        }
        #[cfg(feature = "tui")]
        Command::Tui => return crate::tui::run(engine, lang),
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

pub(crate) fn engine_error(lang: Lang, e: &EngineError) -> ExitCode {
    if let EngineError::PendingApproval(hash) = e {
        return output::pending_approval(hash.clone());
    }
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
        Command::Runs { .. } => "runs".into(),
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
                AgentCommand::Status(_) => "status",
            }
        ),
    }
}

fn doctor(cli: &Cli, lang: Lang, source: LangSource) -> ExitCode {
    crate::doctor::run(cli, lang, source)
}
