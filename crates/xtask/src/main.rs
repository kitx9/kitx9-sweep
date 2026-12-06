//! Workspace maintenance tasks (`cargo run -p xtask -- ...`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use kitx9_sweep_core::{Lang, SCHEMA_VERSION};
use serde::Serialize;

#[derive(Debug, Parser)]
#[command(name = "xtask", about = "Workspace maintenance tasks for kitx9-sweep.")]
struct XtaskCli {
    #[command(subcommand)]
    command: XtaskCommand,
}

#[derive(Debug, Subcommand)]
enum XtaskCommand {
    /// Generate reference files under docs/reference/ (or check they are up to date).
    Reference {
        /// Fail if committed files differ from the generated output.
        #[arg(long)]
        check: bool,
    },
}

#[derive(Debug, Serialize)]
struct CliReference {
    schema: String,
    command: CliCommand,
}

#[derive(Debug, Serialize)]
struct CliCommand {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    about: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    args: Vec<CliArg>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    subcommands: Vec<CliCommand>,
}

#[derive(Debug, Serialize)]
struct CliArg {
    id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    long: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    short: Option<char>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    value_names: Vec<String>,
    required: bool,
    global: bool,
    positional: bool,
    takes_value: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    default_values: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    possible_values: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    help: Option<String>,
}

#[derive(Debug, Serialize)]
struct McpReference {
    schema: String,
    tools: Vec<serde_json::Value>,
}

fn main() -> ExitCode {
    let cli = XtaskCli::parse();
    let root = workspace_root();
    let ref_dir = root.join("docs/reference");

    match cli.command {
        XtaskCommand::Reference { check } => {
            let files = match generate_reference_files() {
                Ok(f) => f,
                Err(e) => {
                    eprintln!("xtask reference failed: {e}");
                    return ExitCode::FAILURE;
                }
            };
            if check {
                match check_reference_files(&ref_dir, &files) {
                    Ok(()) => {
                        println!("Reference files are up to date ({} files).", files.len());
                        ExitCode::SUCCESS
                    }
                    Err(diffs) => {
                        eprintln!("Reference files are out of date:");
                        for diff in diffs {
                            eprintln!("  - {diff}");
                        }
                        eprintln!("Run `just reference` to regenerate them.");
                        ExitCode::FAILURE
                    }
                }
            } else {
                match write_reference_files(&ref_dir, &files) {
                    Ok(()) => {
                        println!(
                            "Wrote {} reference files under {}.",
                            files.len(),
                            ref_dir.display()
                        );
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("Failed to write reference files: {e}");
                        ExitCode::FAILURE
                    }
                }
            }
        }
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("crates/xtask sits two levels below the workspace root")
        .to_path_buf()
}

fn generate_reference_files() -> Result<BTreeMap<PathBuf, String>, String> {
    let mut files = BTreeMap::new();

    let cli_ref = CliReference {
        schema: format!("kitx9-sweep/cli-reference@{SCHEMA_VERSION}"),
        command: export_command(&kitx9_sweep_cli::cli::command(Lang::En)),
    };
    files.insert(PathBuf::from("cli.json"), to_pretty_json(&cli_ref)?);

    for (name, schema) in kitx9_sweep_core::schema::all() {
        let rel = PathBuf::from("schemas").join(format!("{name}.json"));
        files.insert(rel, to_pretty_json(&schema)?);
    }

    let mcp_ref = McpReference {
        schema: format!("kitx9-sweep/mcp-reference@{SCHEMA_VERSION}"),
        tools: Vec::new(),
    };
    files.insert(PathBuf::from("mcp.json"), to_pretty_json(&mcp_ref)?);

    Ok(files)
}

fn to_pretty_json<T: Serialize>(value: &T) -> Result<String, String> {
    let mut s = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    s.push('\n');
    Ok(s)
}

fn export_command(cmd: &clap::Command) -> CliCommand {
    let args = cmd
        .get_arguments()
        .filter(|arg| !arg.is_hide_set())
        .map(export_arg)
        .collect();

    let subcommands = cmd
        .get_subcommands()
        .filter(|sub| sub.get_name() != "help" && !sub.is_hide_set())
        .map(export_command)
        .collect();

    CliCommand {
        name: cmd.get_name().to_owned(),
        version: cmd.get_version().map(str::to_owned),
        about: cmd.get_about().map(ToString::to_string),
        args,
        subcommands,
    }
}

fn export_arg(arg: &clap::Arg) -> CliArg {
    let value_names = arg
        .get_value_names()
        .map(|names| names.iter().map(|n| n.as_str().to_owned()).collect())
        .unwrap_or_default();
    let default_values = arg
        .get_default_values()
        .iter()
        .map(|v| v.to_string_lossy().into_owned())
        .collect();
    let possible_values = arg
        .get_possible_values()
        .into_iter()
        .filter(|pv| !pv.is_hide_set())
        .map(|pv| pv.get_name().to_owned())
        .collect();

    CliArg {
        id: arg.get_id().as_str().to_owned(),
        long: arg.get_long().map(str::to_owned),
        short: arg.get_short(),
        value_names,
        required: arg.is_required_set(),
        global: arg.is_global_set(),
        positional: arg.is_positional(),
        takes_value: arg.get_action().takes_values(),
        default_values,
        possible_values,
        help: arg.get_help().map(ToString::to_string),
    }
}

fn write_reference_files(ref_dir: &Path, files: &BTreeMap<PathBuf, String>) -> Result<(), String> {
    let schemas_dir = ref_dir.join("schemas");
    fs::create_dir_all(&schemas_dir)
        .map_err(|e| format!("create {}: {e}", schemas_dir.display()))?;

    // Remove stale schema files that are no longer generated.
    if let Ok(entries) = fs::read_dir(&schemas_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(rel) = path.strip_prefix(ref_dir)
                && !files.contains_key(rel)
            {
                fs::remove_file(&path).map_err(|e| format!("remove {}: {e}", path.display()))?;
            }
        }
    }

    for (rel, content) in files {
        let dest = ref_dir.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("create {}: {e}", parent.display()))?;
        }
        fs::write(&dest, content).map_err(|e| format!("write {}: {e}", dest.display()))?;
    }
    Ok(())
}

fn check_reference_files(
    ref_dir: &Path,
    files: &BTreeMap<PathBuf, String>,
) -> Result<(), Vec<String>> {
    let mut diffs = Vec::new();

    for (rel, expected) in files {
        let path = ref_dir.join(rel);
        match fs::read_to_string(&path) {
            Ok(actual) if actual == *expected => {}
            Ok(_) => diffs.push(format!("modified: {}", rel.display())),
            Err(_) => diffs.push(format!("missing: {}", rel.display())),
        }
    }

    let schemas_dir = ref_dir.join("schemas");
    if let Ok(entries) = fs::read_dir(&schemas_dir) {
        let mut extras = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("json")
                && let Ok(rel) = path.strip_prefix(ref_dir)
                && !files.contains_key(rel)
            {
                extras.push(rel.display().to_string());
            }
        }
        extras.sort();
        for extra in extras {
            diffs.push(format!("stale: {extra}"));
        }
    }

    if diffs.is_empty() { Ok(()) } else { Err(diffs) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_cli_mcp_and_all_schemas() {
        let files = generate_reference_files().expect("reference generation succeeds");
        assert!(files.contains_key(Path::new("cli.json")));
        assert!(files.contains_key(Path::new("mcp.json")));

        let mcp: serde_json::Value =
            serde_json::from_str(&files[Path::new("mcp.json")]).expect("valid mcp json");
        assert_eq!(mcp["tools"].as_array().unwrap().len(), 0);

        let cli: serde_json::Value =
            serde_json::from_str(&files[Path::new("cli.json")]).expect("valid cli json");
        assert_eq!(cli["command"]["name"], "kitx9-sweep");
        let subs: Vec<&str> = cli["command"]["subcommands"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["name"].as_str().unwrap())
            .collect();
        assert!(subs.contains(&"doctor"));
        assert!(subs.contains(&"scan"));
        assert!(subs.contains(&"agent"));

        for (name, _) in kitx9_sweep_core::schema::all() {
            let rel = PathBuf::from("schemas").join(format!("{name}.json"));
            assert!(files.contains_key(&rel), "missing schema {name}");
        }
    }

    #[test]
    fn write_and_check_round_trip_and_detect_drift() {
        let dir =
            std::env::temp_dir().join(format!("kitx9-sweep-xtask-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let files = generate_reference_files().unwrap();

        write_reference_files(&dir, &files).unwrap();
        assert!(check_reference_files(&dir, &files).is_ok());

        // Drift: modify cli.json
        fs::write(dir.join("cli.json"), "{}\n").unwrap();
        let diffs = check_reference_files(&dir, &files).unwrap_err();
        assert!(diffs.iter().any(|d| d.contains("modified: cli.json")));

        // Drift: stale schema file
        write_reference_files(&dir, &files).unwrap();
        fs::write(dir.join("schemas/stale.json"), "{}\n").unwrap();
        let diffs = check_reference_files(&dir, &files).unwrap_err();
        assert!(diffs.iter().any(|d| d.contains("stale:")));

        // Regenerating cleans up stale files
        write_reference_files(&dir, &files).unwrap();
        assert!(check_reference_files(&dir, &files).is_ok());

        let _ = fs::remove_dir_all(&dir);
    }
}
