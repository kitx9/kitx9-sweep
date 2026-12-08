//! Human `plan` output: local expiry with a relative form, the full path of
//! the saved plan file and the exact approve command. JSON stays unchanged.

#![cfg(unix)]

use std::path::PathBuf;
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_kitx9-sweep");

struct Fixture {
    home: PathBuf,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("kitx9-plan-output-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let cache_root = if cfg!(target_os = "macos") {
            home.join("Library/Caches")
        } else {
            home.join(".cache")
        };
        let target = cache_root.join("kitx9-plan-output-app");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("data.bin"), vec![7u8; 64 * 1024]).unwrap();
        std::fs::create_dir_all(home.join("tmp")).unwrap();
        Self { home }
    }

    fn run(&self, args: &[&str]) -> Output {
        let h = self.home.display().to_string();
        Command::new(BIN)
            .args(args)
            .env_remove("KITX9_SWEEP_LANG")
            .env("HOME", &h)
            .env("XDG_CACHE_HOME", format!("{h}/.cache"))
            .env("XDG_STATE_HOME", format!("{h}/.local/state"))
            .env("XDG_CONFIG_HOME", format!("{h}/.config"))
            .env("XDG_DATA_HOME", format!("{h}/.local/share"))
            .env("TMPDIR", format!("{h}/tmp"))
            .env("KITX9_SWEEP_CONFIG", format!("{h}/no-config.toml"))
            .output()
            .expect("binary runs")
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn line<'a>(text: &'a str, prefix: &str) -> &'a str {
    text.lines()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no `{prefix}` line in:\n{text}"))
}

/// `YYYY-MM-DD HH:MM (in 23 h)` or `(in 24 h)`.
fn assert_local_expiry(line: &str) {
    let rest = line.strip_prefix("Expires: ").unwrap();
    let b = rest.as_bytes();
    let shape_ok = b.len() > 16
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b' '
        && b[13] == b':'
        && rest[..4].bytes().all(|c| c.is_ascii_digit());
    assert!(shape_ok, "{line}");
    assert!(
        rest.ends_with("(in 23 h)") || rest.ends_with("(in 24 h)"),
        "{line}"
    );
    assert!(!rest.contains("unix"), "{line}");
}

#[test]
fn human_plan_prints_local_expiry_the_saved_file_and_the_approve_command() {
    let fx = Fixture::new("human");
    assert_eq!(fx.run(&["scan"]).status.code(), Some(0));
    let out = fx.run(&["plan"]);
    assert_eq!(out.status.code(), Some(0));
    let text = stdout(&out);
    assert_local_expiry(line(&text, "Expires: "));

    let hash = line(&text, "Plan hash: ")
        .trim_start_matches("Plan hash: ")
        .to_owned();
    let file = line(&text, "Plan file: ").trim_start_matches("Plan file: ");
    let path = std::path::Path::new(file);
    assert!(path.is_absolute(), "{file}");
    assert!(path.is_file(), "{file}");
    assert!(file.ends_with(&format!("{hash}.json")), "{file}");
    let confirm = line(&text, "Approve with: ");
    // A path with spaces (macOS "Application Support") is quoted.
    let shown = if file.contains(' ') {
        format!("\"{file}\"")
    } else {
        file.to_owned()
    };
    assert!(
        confirm.starts_with(&format!(
            "Approve with: kitx9-sweep approve {shown}, then type the code "
        )),
        "{confirm}"
    );
    // The printed file is a valid target of `agent status`.
    let st = fx.run(&["agent", "status", "--plan", file]);
    assert_eq!(st.status.code(), Some(75));
}

#[test]
fn output_file_is_the_one_to_approve_and_json_keeps_unix_ms() {
    let fx = Fixture::new("file");
    assert_eq!(fx.run(&["scan"]).status.code(), Some(0));
    let file = fx.home.join("tmp/my plan.json");
    let out = fx.run(&["plan", "-o", file.to_str().unwrap()]);
    let text = stdout(&out);
    assert!(
        line(&text, "Plan file: ").ends_with("tmp/my plan.json"),
        "{text}"
    );
    assert!(
        line(&text, "Approve with: ").starts_with("Approve with: kitx9-sweep approve \""),
        "{text}"
    );

    let json = fx.run(&["plan", "--json"]);
    let v: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert!(v["expires_at"].is_i64() && v["created_at"].is_i64());
    assert_eq!(v["schema"], "kitx9-sweep/plan-view@4");
}
