//! End to end on a fixture home: scan -> plan -> apply (exit 75, not
//! approved) -> approve on a real pseudo-terminal -> apply -> runs -> undo ->
//! purge. Everything lives in a temp HOME, so no real file or state directory
//! is touched, and `KITX9_SWEEP_TEST_TRASH_DIR` points the trash adapter at a
//! directory in that HOME, so the real trash is never touched either.

#![cfg(unix)]

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::mpsc;
use std::time::Duration;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

const BIN: &str = env!("CARGO_BIN_EXE_kitx9-sweep");

struct Fixture {
    home: PathBuf,
    /// The cache directory the scan must find and apply must trash.
    target: PathBuf,
}

/// What `run_on_pty` types at the prompt.
enum Answer<'a> {
    /// Nothing: the command asks no question.
    None,
    /// This text, at the plan approval prompt.
    Plan(&'a str),
    /// The code the auto-approve prompt shows (`Type XXXX to turn on`).
    PolicyCode,
    /// This text, at the auto-approve prompt.
    Policy(&'a str),
}

impl Fixture {
    fn new() -> Self {
        Self::named("main")
    }

    fn named(tag: &str) -> Self {
        let home =
            std::env::temp_dir().join(format!("kitx9-sweep-e2e-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let cache_root = if cfg!(target_os = "macos") {
            home.join("Library/Caches")
        } else {
            home.join(".cache")
        };
        let target = cache_root.join(format!("kitx9-e2e-app-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(target.join("sub")).unwrap();
        std::fs::write(target.join("data.bin"), vec![7u8; 64 * 1024]).unwrap();
        std::fs::write(target.join("sub/more.bin"), vec![9u8; 1024]).unwrap();
        std::fs::create_dir_all(home.join("tmp")).unwrap();
        Self { home, target }
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        let h = self.home.display().to_string();
        vec![
            ("HOME", h.clone()),
            ("XDG_CACHE_HOME", format!("{h}/.cache")),
            ("XDG_STATE_HOME", format!("{h}/.local/state")),
            ("XDG_CONFIG_HOME", format!("{h}/.config")),
            ("XDG_DATA_HOME", format!("{h}/.local/share")),
            ("TMPDIR", format!("{h}/tmp")),
            ("KITX9_SWEEP_CONFIG", format!("{h}/no-config.toml")),
            (
                "KITX9_SWEEP_TEST_TRASH_DIR",
                self.trash().display().to_string(),
            ),
        ]
    }

    /// The directory that stands in for the OS trash.
    fn trash(&self) -> PathBuf {
        self.home.join("test-trash")
    }

    fn run(&self, args: &[&str]) -> Output {
        let mut cmd = Command::new(BIN);
        cmd.args(args).env_remove("KITX9_SWEEP_LANG");
        for (k, v) in self.env() {
            cmd.env(k, v);
        }
        cmd.output().expect("binary runs")
    }

    /// Runs `approve <hash>` on a pseudo-terminal and types `answer`.
    /// Returns (exit code, terminal output).
    fn approve_on_pty(&self, hash: &str, answer: &str) -> (u32, String) {
        self.run_on_pty(&["approve", hash], Answer::Plan(answer))
    }

    /// Runs the binary with `args` on a pseudo-terminal (stdin and stdout
    /// both terminals). With `answer`, types it at the approval prompt.
    /// Returns (exit code, terminal output).
    fn run_on_pty(&self, args: &[&str], answer: Answer<'_>) -> (u32, String) {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: 200,
                pixel_width: 0,
                pixel_height: 0,
            })
            .expect("pty");
        let mut cmd = CommandBuilder::new(BIN);
        cmd.args(["--lang", "en"]);
        cmd.args(args);
        cmd.env_remove("KITX9_SWEEP_LANG");
        for (k, v) in self.env() {
            cmd.env(k, v);
        }
        let mut child = pair.slave.spawn_command(cmd).expect("spawn on pty");
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let mut writer = pair.master.take_writer().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                    break;
                }
            }
        });
        let mut seen = String::new();
        let mut typed = matches!(answer, Answer::None);
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        let status = loop {
            while let Ok(chunk) = rx.try_recv() {
                seen.push_str(&String::from_utf8_lossy(&chunk));
            }
            // The prompt is the last thing written before the program reads.
            let text = match &answer {
                Answer::Plan(a) if seen.contains("to approve") => Some((*a).to_owned()),
                Answer::Policy(a) if seen.contains("to turn on") => Some((*a).to_owned()),
                Answer::PolicyCode if seen.contains("to turn on") => seen
                    .rsplit("Type ")
                    .next()
                    .map(|rest| rest.chars().take(4).collect()),
                _ => None,
            };
            if let Some(text) = text.filter(|_| !typed)
                && seen.trim_end().ends_with(':')
            {
                writer.write_all(format!("{text}\r").as_bytes()).unwrap();
                writer.flush().unwrap();
                typed = true;
            }
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{args:?} timed out; saw: {seen}"
            );
            std::thread::sleep(Duration::from_millis(25));
        };
        while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(200)) {
            seen.push_str(&String::from_utf8_lossy(&chunk));
        }
        (status.exit_code(), seen)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.home);
    }
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}\nstderr: {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

#[test]
fn scan_plan_approve_apply_runs_undo_purge() {
    let fx = Fixture::new();
    let target = fx.target.to_str().unwrap();

    // scan: lists the fixture directory and saves the scan for `plan`.
    let out = fx.run(&["agent", "scan"]);
    assert_eq!(out.status.code(), Some(0));
    let scan = json(&out);
    let item = scan["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["path"] == target)
        .expect("fixture listed by scan");
    assert_eq!(item["rule"], "app-cache.user-apps");
    assert_eq!(item["selected"], true);

    // plan: reuses the saved scan and stores the plan.
    let out = fx.run(&["agent", "plan"]);
    assert_eq!(out.status.code(), Some(0));
    let plan = json(&out);
    assert_eq!(plan["schema"], "kitx9-sweep/plan-view@4");
    assert_eq!(plan["totals"]["items"], 1);
    let hash = plan["plan_hash"].as_str().unwrap().to_owned();
    let code = plan["confirmation_code"].as_str().unwrap().to_owned();

    // apply before approval: exit 75 with the pending-approval body.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(75));
    let pending = json(&out);
    assert_eq!(pending["schema"], "kitx9-sweep/pending@1");
    assert_eq!(pending["code"], "pending_approval");
    assert_eq!(pending["how"], format!("kitx9-sweep approve {hash}"));
    assert_eq!(pending["plan_hash"], hash);
    assert_eq!(pending["confirmation_code"], code);
    assert!(fx.target.exists(), "nothing is touched before approval");

    // approve: a wrong code is a denial and does not unlock apply.
    let (exit, _) = fx.approve_on_pty(&hash, "ZZZZ");
    assert_ne!(exit, 0);
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(75));

    // approve: the right code on a real terminal.
    let (exit, seen) = fx.approve_on_pty(&hash, &code);
    assert_eq!(exit, 0, "approve failed; terminal output: {seen}");
    assert!(seen.contains(target), "summary lists the path: {seen}");

    // apply: runs and trashes the directory.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let report = json(&out);
    assert_eq!(report["status"], "completed");
    assert_eq!(report["skipped"].as_array().unwrap().len(), 0);
    assert!(!fx.target.exists(), "directory moved to the trash");
    let run_id = report["run_id"].as_str().unwrap().to_owned();

    // runs: the run is listed and shows its entry.
    let out = fx.run(&["runs", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let runs = json(&out);
    assert!(
        runs["runs"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["id"] == run_id && r["plan_hash"] == hash),
        "{runs}"
    );
    let out = fx.run(&["runs", "show", &run_id, "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let detail = json(&out);
    let entries = detail["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1);
    // The item went to the test trash, never to the real one, and the
    // ticket records what landed there.
    let trash_path = PathBuf::from(entries[0]["ticket"]["trash_path"].as_str().unwrap());
    assert!(trash_path.starts_with(fx.trash()), "{detail}");
    assert!(trash_path.exists());
    assert!(
        entries[0]["ticket"]["identity"]["inode"].is_u64(),
        "{detail}"
    );
    assert_eq!(entries[0]["ticket"]["state"]["kind"], "in_trash");

    // undo: restores the files from the trash.
    let out = fx.run(&["undo", &run_id, "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(json(&out)["restored_count"], 1);
    assert_eq!(
        std::fs::read(fx.target.join("data.bin")).unwrap().len(),
        64 * 1024
    );
    assert_eq!(
        std::fs::read(fx.target.join("sub/more.bin")).unwrap().len(),
        1024
    );

    // The approval was used up by the first apply: undoing the run does not
    // let the same plan run again, and it cannot be approved again.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(1));
    let refused = json(&out);
    assert_eq!(refused["code"], "plan_already_applied", "{refused}");
    assert!(fx.target.exists(), "nothing was trashed again");
    let (exit, seen) = fx.approve_on_pty(&hash, &code);
    assert_eq!(exit, 1, "{seen}");
    assert!(seen.contains("plan_already_applied"), "{seen}");

    // A second round (new plan, new approval).
    assert_eq!(fx.run(&["agent", "scan"]).status.code(), Some(0));
    let plan = json(&fx.run(&["agent", "plan"]));
    let hash = plan["plan_hash"].as_str().unwrap().to_owned();
    let code = plan["confirmation_code"].as_str().unwrap().to_owned();
    let (exit, seen) = fx.approve_on_pty(&hash, &code);
    assert_eq!(exit, 0, "{seen}");
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(0));
    assert!(!fx.target.exists());

    // A config retention below the default is an immediate purge: without a
    // terminal it is refused and nothing is deleted or logged.
    let audit = fx.home.join(audit_path());
    let config = fx.home.join("no-config.toml");
    std::fs::write(&config, "[purge]\nretention_hours = 0\n").unwrap();
    let before = std::fs::read_to_string(&audit).unwrap();
    let out = fx.run(&["purge", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "purge_needs_tty");
    let out = fx.run(&["purge", "--purge-now", "--json"]);
    assert_eq!(json(&out)["code"], "purge_needs_tty");
    assert_eq!(std::fs::read_to_string(&audit).unwrap(), before);
    std::fs::remove_file(&config).unwrap();

    // At a terminal, `--purge-now` frees what the trash holds.
    let (exit, seen) = fx.run_on_pty(&["purge", "--purge-now", "--json"], Answer::None);
    assert_eq!(exit, 0, "{seen}");
    let start = seen.find('{').unwrap_or_else(|| panic!("no JSON: {seen}"));
    let purge: serde_json::Value =
        serde_json::from_str(seen[start..].trim()).unwrap_or_else(|e| panic!("{e}: {seen}"));
    assert!(purge["purged_items"].as_u64().unwrap() >= 1, "{purge}");
    assert!(
        purge["freed_bytes"].as_u64().unwrap() >= 64 * 1024,
        "{purge}"
    );
    let trash_dir = if cfg!(target_os = "linux") {
        fx.trash().join("files")
    } else {
        fx.trash()
    };
    assert_eq!(
        std::fs::read_dir(&trash_dir).unwrap().count(),
        0,
        "purge emptied what this test trashed"
    );

    // A second purge (default retention, no terminal needed) finds nothing
    // left to do and logs nothing new.
    let before = std::fs::read_to_string(&audit).unwrap();
    let out = fx.run(&["purge", "--json"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(json(&out)["purged_items"], 0);
    assert_eq!(std::fs::read_to_string(&audit).unwrap(), before);
}

/// The audit log, relative to the fixture HOME.
fn audit_path() -> &'static str {
    if cfg!(target_os = "macos") {
        "Library/Application Support/kitx9-sweep/audit.jsonl"
    } else {
        ".local/state/kitx9-sweep/audit.jsonl"
    }
}

/// Auto-approve (ADR 0010): off by default, turned on only on a terminal
/// with the policy's code, then `agent apply` runs covered plans without a
/// code and records `approved_by: policy`. Narrowing and turning it off
/// need no terminal; the agent can only read it.
#[test]
fn auto_approve_policy_end_to_end() {
    let fx = Fixture::named("auto");
    let policy = |fx: &Fixture| json(&fx.run(&["agent", "policy"]));

    assert_eq!(fx.run(&["agent", "scan"]).status.code(), Some(0));
    let plan = json(&fx.run(&["agent", "plan"]));
    let hash = plan["plan_hash"].as_str().unwrap().to_owned();

    // Off: exit 75, and pending@1 says why the policy did not cover it.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(75));
    let pending = json(&out);
    assert_eq!(pending["schema"], "kitx9-sweep/pending@1");
    assert_eq!(pending["policy_gaps"][0]["code"], "policy_off", "{pending}");
    let p = policy(&fx);
    assert_eq!(p["schema"], "kitx9-sweep/policy-status@1");
    assert_eq!(p["state"], "off");

    // Turning it on needs a terminal: a pipe is refused, nothing changes.
    let out = fx.run(&["policy", "auto", "on", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "approval_needs_tty");
    assert_eq!(policy(&fx)["state"], "off");

    // A wrong code changes nothing.
    let (exit, seen) = fx.run_on_pty(&["policy", "auto", "on"], Answer::Policy("ZZZZ"));
    assert_ne!(exit, 0, "{seen}");
    assert_eq!(policy(&fx)["state"], "off");

    // The right code, with a size limit smaller than the plan.
    let (exit, seen) = fx.run_on_pty(
        &["policy", "auto", "on", "--max-size", "10K"],
        Answer::PolicyCode,
    );
    assert_eq!(exit, 0, "{seen}");
    let p = policy(&fx);
    assert_eq!(p["state"], "on", "{p}");
    assert_eq!(p["policy"]["max_bytes"], 10_000);
    assert_eq!(p["policy"]["approved_by"], "tty");
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(out.status.code(), Some(75));
    assert_eq!(json(&out)["policy_gaps"][0]["code"], "over_max_bytes");
    assert!(fx.target.exists());

    // Raising the limit is a widening: it needs the code again.
    let out = fx.run(&["policy", "auto", "on", "--max-size", "10M"]);
    assert_eq!(json(&out)["code"], "approval_needs_tty");
    let (exit, seen) = fx.run_on_pty(
        &["policy", "auto", "on", "--max-size", "10M"],
        Answer::PolicyCode,
    );
    assert_eq!(exit, 0, "{seen}");
    let policy_hash = policy(&fx)["policy_hash"].as_str().unwrap().to_owned();

    // Now the agent's apply runs without anyone typing a code.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    let run_id = json(&out)["run_id"].as_str().unwrap().to_owned();
    assert!(!fx.target.exists(), "moved to the trash");
    let detail = json(&fx.run(&["runs", "show", &run_id, "--json"]));
    assert_eq!(detail["approved_by"], "policy", "{detail}");
    let status = json(&fx.run(&["agent", "status", &hash]));
    assert_eq!(status["approved_by"], "policy", "{status}");
    assert_eq!(status["auto_approve"]["state"], "on");
    let run_file = fx
        .home
        .join(audit_path())
        .with_file_name("runs")
        .join(format!("{run_id}.json"));
    let run: serde_json::Value = serde_json::from_slice(&std::fs::read(run_file).unwrap()).unwrap();
    assert_eq!(run["approved_by"], "policy");
    assert_eq!(run["policy_hash"], policy_hash);
    assert_eq!(run["auto"], true);
    let audit = std::fs::read_to_string(fx.home.join(audit_path())).unwrap();
    let approved: Vec<serde_json::Value> = audit
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .filter(|r: &serde_json::Value| r["event"] == "plan_approved")
        .collect();
    assert_eq!(approved.len(), 1);
    assert_eq!(approved[0]["by"], "policy");
    assert_eq!(approved[0]["policy_hash"], policy_hash);
    assert!(audit.contains("\"policy_approved\""));

    // The used-up rule still holds.
    let out = fx.run(&["agent", "apply", "--plan", &hash]);
    assert_eq!(json(&out)["code"], "plan_already_applied");

    // Narrowing needs no terminal and no code; neither does turning it off.
    let out = fx.run(&["policy", "auto", "on", "--max-size", "1K", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert_eq!(policy(&fx)["policy"]["max_bytes"], 1_000);
    let out = fx.run(&["policy", "auto", "off"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(policy(&fx)["state"], "off");
    let human = fx.run(&["policy", "show"]);
    assert!(String::from_utf8_lossy(&human.stdout).contains("Auto-approve is off"));
}

/// With auto-approve on, nobody reads the plan an agent hands to
/// `agent apply --plan`. A plan file whose item is not what its rule
/// targets is refused before anything is touched, and one whose item is
/// not what the rule finds on disk now waits for a human (exit 75,
/// `item_not_from_rule`).
#[test]
fn a_forged_plan_file_under_the_policy_trashes_nothing() {
    use kitx9_sweep_core::{ItemId, Plan, Risk, RuleId};

    let fx = Fixture::named("forged");
    let (exit, seen) = fx.run_on_pty(
        &["policy", "auto", "on", "--allow-user-data"],
        Answer::PolicyCode,
    );
    assert_eq!(exit, 0, "{seen}");
    let documents = fx.home.join("Documents");
    std::fs::create_dir_all(&documents).unwrap();
    std::fs::write(documents.join("thesis.odt"), b"years of work").unwrap();

    assert_eq!(fx.run(&["agent", "scan"]).status.code(), Some(0));
    let real_file = fx.home.join("plan.json");
    let out = fx.run(&["agent", "plan", "-o", real_file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(0));
    let real: Plan = serde_json::from_slice(&std::fs::read(&real_file).unwrap()).unwrap();
    assert_eq!(real.items.len(), 1, "{real:?}");
    let write = |name: &str, plan: &Plan| {
        let path = fx.home.join(name);
        std::fs::write(&path, serde_json::to_vec(plan).unwrap()).unwrap();
        path.display().to_string()
    };
    let untouched = || {
        assert!(documents.join("thesis.odt").exists());
        assert!(fx.target.exists());
        let trashed = std::fs::read_dir(fx.trash()).map_or(0, |d| d.count());
        assert_eq!(trashed, 0);
        let runs = json(&fx.run(&["runs", "--json"]));
        assert_eq!(runs["runs"].as_array().map_or(0, Vec::len), 0, "{runs}");
    };

    // A cache rule pointed at the documents folder, as a mild risk.
    let mut items = real.items.clone();
    let docs = documents.display().to_string();
    items[0].item.id = ItemId::from_path(&docs);
    items[0].item.path = docs;
    items[0].item.rule = RuleId::new("node.npm-cache").unwrap();
    items[0].item.risk = Risk::Regenerable;
    let forged = write("forged.json", &Plan::new(real.os, real.created_at, items));
    let out = fx.run(&["agent", "apply", "--plan", &forged]);
    assert_eq!(json(&out)["code"], "invalid_plan", "{}", json(&out));
    assert_ne!(out.status.code(), Some(0));
    untouched();

    // The real item, said to be smaller than it is: the rules check passes,
    // but it is not what the rule finds on disk, so the policy waits.
    let mut items = real.items.clone();
    items[0].item.bytes.bytes_logical = 1;
    items[0].item.bytes.bytes_reclaimable = 1;
    let smaller = write("smaller.json", &Plan::new(real.os, real.created_at, items));
    let out = fx.run(&["agent", "apply", "--plan", &smaller]);
    assert_eq!(out.status.code(), Some(75));
    assert_eq!(
        json(&out)["policy_gaps"][0]["code"],
        "item_not_from_rule",
        "{}",
        json(&out)
    );
    untouched();

    // The plan as made runs under the policy.
    let out = fx.run(&["agent", "apply", "--plan", real_file.to_str().unwrap()]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(!fx.target.exists());
    assert!(documents.join("thesis.odt").exists());
}
