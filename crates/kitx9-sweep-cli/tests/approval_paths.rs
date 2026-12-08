//! Approval is human-only: the `approve` command refuses without a TTY, has
//! no flag that skips the confirmation code, and no agent command or MCP tool
//! can reach it.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use clap::CommandFactory;
use kitx9_sweep_cli::cli::Cli;

/// Flags that would let a script approve without a human.
const BYPASS_FLAGS: &[&str] = &[
    "yes",
    "y",
    "force",
    "assume-yes",
    "non-interactive",
    "no-confirm",
    "confirm",
    "code",
    "approve",
    "auto-approve",
];

fn walk<'a>(
    cmd: &'a clap::Command,
    path: Vec<String>,
    out: &mut Vec<(Vec<String>, &'a clap::Command)>,
) {
    for sub in cmd.get_subcommands() {
        let mut p = path.clone();
        p.push(sub.get_name().to_owned());
        out.push((p.clone(), sub));
        walk(sub, p, out);
    }
}

fn mentions_approval(s: &str) -> bool {
    s.to_ascii_lowercase().contains("approv")
}

#[test]
fn no_agent_command_can_reach_approve() {
    let root = Cli::command();
    let mut all = vec![];
    walk(&root, vec![], &mut all);
    let agent_paths: Vec<_> = all
        .iter()
        .filter(|(p, _)| p.first().map(String::as_str) == Some("agent"))
        .collect();
    assert!(agent_paths.len() > 1, "agent subcommands exist");
    for (path, cmd) in agent_paths {
        assert!(
            !mentions_approval(cmd.get_name()) && !cmd.get_all_aliases().any(mentions_approval),
            "agent command {path:?} looks like an approval path"
        );
        for arg in cmd.get_arguments() {
            let id = arg.get_id().as_str();
            let long = arg.get_long().unwrap_or("");
            assert!(
                !mentions_approval(id) && !mentions_approval(long),
                "agent command {path:?} has approval argument {id}"
            );
            assert!(
                !BYPASS_FLAGS.contains(&long),
                "agent command {path:?} has bypass flag --{long}"
            );
        }
    }
    // `mcp` takes no subcommands, so it cannot route to `approve` either.
    let mcp = root.find_subcommand("mcp").expect("mcp command");
    assert_eq!(mcp.get_subcommands().count(), 0);
}

/// `agent policy` only reads: it takes no subcommand and no argument, so no
/// agent command can turn auto-approve on, widen it or even narrow it.
#[test]
fn agent_policy_is_read_only() {
    let root = Cli::command();
    let agent = root.find_subcommand("agent").expect("agent command");
    let policy = agent.find_subcommand("policy").expect("agent policy");
    assert_eq!(policy.get_subcommands().count(), 0);
    assert_eq!(
        policy
            .get_arguments()
            .filter(|a| !a.is_global_set())
            .count(),
        0
    );
    let mut all = vec![];
    walk(agent, vec![], &mut all);
    for (path, cmd) in all {
        let name = cmd.get_name();
        assert!(
            !["auto", "on", "set", "widen", "enable"].contains(&name),
            "agent command {path:?} could write the policy"
        );
    }
    let out = Command::new(env!("CARGO_BIN_EXE_kitx9-sweep"))
        .args(["agent", "policy", "auto", "on"])
        .stdin(Stdio::null())
        .output()
        .expect("binary runs");
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn policy_auto_on_has_no_bypass_flag() {
    let root = Cli::command();
    let on = root
        .find_subcommand("policy")
        .and_then(|p| p.find_subcommand("auto"))
        .and_then(|a| a.find_subcommand("on"))
        .expect("policy auto on");
    for arg in on.get_arguments() {
        if let Some(long) = arg.get_long() {
            assert!(!BYPASS_FLAGS.contains(&long), "policy auto on has --{long}");
        }
        assert_ne!(arg.get_short(), Some('y'));
    }
}

#[test]
fn approve_has_no_bypass_flag() {
    let root = Cli::command();
    let approve = root.find_subcommand("approve").expect("approve command");
    assert_eq!(approve.get_subcommands().count(), 0);
    for arg in approve.get_arguments() {
        if arg.is_global_set() {
            continue;
        }
        if let Some(long) = arg.get_long() {
            assert!(!BYPASS_FLAGS.contains(&long), "approve has --{long}");
        }
        if let Some(short) = arg.get_short() {
            assert_ne!(short, 'y', "approve has -y");
        }
    }
    let positional: Vec<_> = approve
        .get_arguments()
        .filter(|a| a.is_positional())
        .map(|a| a.get_id().as_str().to_owned())
        .collect();
    assert_eq!(positional, ["target"]);
}

#[test]
fn mcp_exposes_no_approval_tool() {
    assert!(!kitx9_sweep_mcp::TOOLS.iter().any(|t| mentions_approval(t)));
}

/// The in-app confirmation (ADR 0011) belongs to the desktop app alone: no
/// source of the command line or the MCP server can mark an approval so.
#[test]
fn no_cli_or_mcp_source_can_record_an_in_app_confirmation() {
    fn check(dir: &Path, seen: &mut usize) {
        for entry in std::fs::read_dir(dir).expect("read src dir") {
            let entry = entry.expect("dir entry");
            let kind = entry.file_type().expect("file type");
            let path = entry.path();
            // Never follow links.
            if kind.is_dir() {
                check(&path, seen);
            } else if kind.is_file() && path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("read source");
                for banned in ["GuiConfirm", "with_method"] {
                    assert!(
                        !text.contains(banned),
                        "{} names `{banned}`",
                        path.display()
                    );
                }
                *seen += 1;
            }
        }
    }
    let cli = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    check(&cli.join("src"), &mut seen);
    check(&cli.join("../kitx9-sweep-mcp/src"), &mut seen);
    assert!(seen > 1, "no source files found");
}

fn approve_with_piped_stdin(target: &str, typed: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kitx9-sweep"))
        .args(["approve", target])
        .env_remove("KITX9_SWEEP_LANG")
        .env("KITX9_SWEEP_CONFIG", "/nonexistent/kitx9-sweep/config.toml")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("binary runs");
    // The child may exit before reading; a broken pipe is fine.
    let _ = child.stdin.take().unwrap().write_all(typed.as_bytes());
    child.wait_with_output().expect("binary exits")
}

#[test]
fn approve_refuses_without_a_tty() {
    let hash = "ab".repeat(32);
    // Even the right confirmation code on a pipe is refused.
    for (target, typed) in [
        (hash.as_str(), "AB12\n"),
        (
            hash.as_str(),
            &format!("{}\n", hash[..4].to_ascii_uppercase()),
        ),
        ("/nonexistent/kitx9-sweep/plan.json", "yes\n"),
    ] {
        let out = approve_with_piped_stdin(target, typed);
        assert_eq!(out.status.code(), Some(1), "{target}");
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
            panic!(
                "stdout is not JSON ({e}): {}",
                String::from_utf8_lossy(&out.stdout)
            )
        });
        assert_eq!(json["code"], "approval_needs_tty");
        assert_eq!(json["exit_code"], 1);
    }
}

#[test]
fn approve_rejects_a_yes_flag() {
    let out = Command::new(env!("CARGO_BIN_EXE_kitx9-sweep"))
        .args(["approve", "--yes", &"ab".repeat(32)])
        .stdin(Stdio::null())
        .output()
        .expect("binary runs");
    assert_eq!(out.status.code(), Some(2));
}
