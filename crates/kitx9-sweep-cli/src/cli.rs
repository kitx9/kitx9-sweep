//! Command-line grammar. Command summaries are localized at runtime from
//! message keys `cli.cmd.*` (see [`command`]).

use std::path::PathBuf;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n::text;

#[derive(Debug, Parser)]
#[command(
    name = "kitx9-sweep",
    version,
    propagate_version = true,
    arg_required_else_help = true
)]
pub struct Cli {
    /// Language for human-readable text: en or vi (default: en).
    #[arg(long, global = true, value_name = "LANG", value_parser = parse_lang)]
    pub lang: Option<Lang>,

    /// Print JSON instead of human-readable text.
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

fn parse_lang(s: &str) -> Result<Lang, String> {
    s.parse()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Scope {
    Global,
    Projects,
    All,
}

#[derive(Debug, Clone, Args)]
pub struct ScanArgs {
    /// What to scan.
    #[arg(long, value_enum, default_value_t = Scope::Global)]
    pub scope: Scope,
    /// Project root for the `projects` scope (repeatable).
    #[arg(long = "root", value_name = "DIR")]
    pub roots: Vec<PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct PlanArgs {
    /// Pick the cheapest items until this much space is reclaimable, e.g. 50GB.
    #[arg(long, value_name = "SIZE")]
    pub free: Option<String>,
    /// Risk levels to include (repeatable): regenerable, redownload, user_data.
    #[arg(long = "risk", value_name = "RISK")]
    pub risks: Vec<String>,
    /// Skip items smaller than this, e.g. 100MB.
    #[arg(long, value_name = "SIZE")]
    pub min_size: Option<String>,
    /// Only items untouched for this long, e.g. 14d.
    #[arg(long, value_name = "AGE")]
    pub older_than: Option<String>,
    /// Write the plan to this file.
    #[arg(short = 'o', long = "output", value_name = "FILE")]
    pub output: Option<PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct ApplyArgs {
    /// Approved plan file.
    #[arg(long, value_name = "FILE")]
    pub plan: PathBuf,
}

#[derive(Debug, Clone, Args)]
pub struct StatusArgs {
    /// Plan file to report on.
    #[arg(long, value_name = "FILE", conflicts_with = "hash")]
    pub plan: Option<PathBuf>,
    /// Hash of a stored plan to report on.
    #[arg(value_name = "PLAN_HASH")]
    pub hash: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    Scan(ScanArgs),
    Plan(PlanArgs),
    Explain {
        /// Item id or path.
        target: String,
    },
    Approve {
        /// Plan hash (64 hex characters) or plan file to approve.
        #[arg(value_name = "PLAN_HASH|FILE")]
        target: String,
    },
    Apply(ApplyArgs),
    Runs {
        #[command(subcommand)]
        action: Option<RunsCommand>,
    },
    Undo {
        /// Run id from `runs`.
        run_id: String,
    },
    Purge {
        /// Delete now instead of after the retention period (TTY only).
        #[arg(long)]
        purge_now: bool,
    },
    Policy {
        #[command(subcommand)]
        action: PolicyCommand,
    },
    Doctor,
    Emergency,
    #[cfg(feature = "tui")]
    Tui,
    Mcp,
    Agent {
        #[command(subcommand)]
        action: AgentCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum RunsCommand {
    Show {
        /// Run id from `runs`.
        run_id: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum PolicyCommand {
    Show,
    Auto {
        #[command(subcommand)]
        action: AutoCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum AutoCommand {
    On(AutoOnArgs),
    Off,
}

/// The limits of `policy auto on`. Leaving a flag out keeps the guard rail
/// at its default: no user data, no native commands, no size limit, no
/// expiry.
#[derive(Debug, Clone, Args)]
pub struct AutoOnArgs {
    /// Also run plans with user data items without a code.
    #[arg(long)]
    pub allow_user_data: bool,
    /// Also run native cleanup commands (not undoable) without a code.
    #[arg(long)]
    pub allow_native_commands: bool,
    /// Largest plan one apply may run without a code, e.g. 20G.
    #[arg(long, value_name = "SIZE")]
    pub max_size: Option<String>,
    /// Turn auto-approve off by itself after this long, e.g. 30d or 2w.
    #[arg(long, value_name = "AGE")]
    pub expires: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum AgentCommand {
    Scan(ScanArgs),
    Plan(PlanArgs),
    Apply(ApplyArgs),
    Status(StatusArgs),
    /// Read-only: agents cannot change the policy.
    Policy,
}

/// Subcommand path -> message key for its summary.
const SUMMARIES: &[(&[&str], &str)] = &[
    (&["scan"], "cli.cmd.scan"),
    (&["plan"], "cli.cmd.plan"),
    (&["explain"], "cli.cmd.explain"),
    (&["approve"], "cli.cmd.approve"),
    (&["apply"], "cli.cmd.apply"),
    (&["runs"], "cli.cmd.runs"),
    (&["runs", "show"], "cli.cmd.runs_show"),
    (&["undo"], "cli.cmd.undo"),
    (&["purge"], "cli.cmd.purge"),
    (&["policy"], "cli.cmd.policy"),
    (&["policy", "show"], "cli.cmd.policy_show"),
    (&["policy", "auto"], "cli.cmd.policy_auto"),
    (&["policy", "auto", "on"], "cli.cmd.policy_auto_on"),
    (&["policy", "auto", "off"], "cli.cmd.policy_auto_off"),
    (&["doctor"], "cli.cmd.doctor"),
    (&["emergency"], "cli.cmd.emergency"),
    (&["tui"], "cli.cmd.tui"),
    (&["mcp"], "cli.cmd.mcp"),
    (&["agent"], "cli.cmd.agent"),
    (&["agent", "scan"], "cli.cmd.agent_scan"),
    (&["agent", "plan"], "cli.cmd.agent_plan"),
    (&["agent", "apply"], "cli.cmd.agent_apply"),
    (&["agent", "status"], "cli.cmd.agent_status"),
    (&["agent", "policy"], "cli.cmd.agent_policy"),
];

/// The clap command with summaries rendered in `lang`.
pub fn command(lang: Lang) -> clap::Command {
    let mut cmd = Cli::command().about(text(lang, "cli.about"));
    for (path, key) in SUMMARIES {
        cmd = set_about(cmd, path, text(lang, key));
    }
    cmd
}

fn set_about(cmd: clap::Command, path: &[&str], about: String) -> clap::Command {
    match path {
        [] => cmd.about(about),
        [first, rest @ ..] => {
            if cmd.find_subcommand(first).is_none() {
                // Feature-gated command (e.g. `tui`) not in this build.
                return cmd;
            }
            cmd.mut_subcommand(*first, |sub| set_about(sub, rest, about))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grammar_is_valid() {
        command(Lang::En).debug_assert();
    }

    #[test]
    fn every_subcommand_has_a_localized_summary() {
        fn walk(cmd: &clap::Command, prefix: Vec<String>, out: &mut Vec<Vec<String>>) {
            for sub in cmd.get_subcommands().filter(|s| s.get_name() != "help") {
                let mut p = prefix.clone();
                p.push(sub.get_name().to_owned());
                out.push(p.clone());
                walk(sub, p, out);
            }
        }
        let mut paths = vec![];
        walk(&Cli::command(), vec![], &mut paths);
        for p in paths {
            assert!(
                SUMMARIES
                    .iter()
                    .any(|(sp, _)| sp.iter().copied().eq(p.iter().map(String::as_str))),
                "no summary key for {p:?}"
            );
        }
        let en = kitx9_sweep_core::i18n::catalog(Lang::En);
        for (_, key) in SUMMARIES {
            assert!(en.contains_key(*key), "{key}");
        }
    }
}
