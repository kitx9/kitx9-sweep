//! `agent status` end to end: every state and exit code, against a state
//! directory inside a temp HOME. Nothing real is read or written.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use kitx9_sweep_core::{
    Approval, ApprovedBy, Bytes, Category, Item, ItemId, Os, Plan, PlanAction, PlanItem, Risk,
    RuleId, Run, RunId, RunStatus, Timestamp,
};
use kitx9_sweep_engine::ports::StateStore;
use kitx9_sweep_platform::common::state::FsStateStore;

const BIN: &str = env!("CARGO_BIN_EXE_kitx9-sweep");
const HOUR_MS: i64 = 3_600_000;

struct Home {
    dir: PathBuf,
    store: FsStateStore,
}

impl Home {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("kitx9-status-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("tmp")).unwrap();
        let state = if cfg!(target_os = "macos") {
            dir.join("Library/Application Support/kitx9-sweep")
        } else if cfg!(windows) {
            dir.join("local/kitx9-sweep")
        } else {
            dir.join(".local/state/kitx9-sweep")
        };
        Self {
            dir,
            store: FsStateStore::new(state),
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        let h = self.dir.display().to_string();
        Command::new(BIN)
            .args(args)
            .env_remove("KITX9_SWEEP_LANG")
            .env("HOME", &h)
            .env("USERPROFILE", &h)
            .env("LOCALAPPDATA", format!("{h}/local"))
            .env("APPDATA", format!("{h}/roaming"))
            .env("XDG_STATE_HOME", format!("{h}/.local/state"))
            .env("XDG_CONFIG_HOME", format!("{h}/.config"))
            .env("XDG_CACHE_HOME", format!("{h}/.cache"))
            .env("XDG_DATA_HOME", format!("{h}/.local/share"))
            .env("TMPDIR", format!("{h}/tmp"))
            .env("KITX9_SWEEP_CONFIG", format!("{h}/no-config.toml"))
            .output()
            .expect("binary runs")
    }

    /// A stored plan created `age_ms` ago (24 h life).
    fn plan(&self, name: &str, age_ms: i64) -> Plan {
        let created = Timestamp::from_unix_ms(now_ms() - age_ms);
        let path = format!("/nonexistent/{name}");
        let item = Item {
            id: ItemId::from_path(&path),
            path,
            category: Category::Go,
            risk: Risk::Regenerable,
            rule: RuleId::new("go.build-cache").unwrap(),
            bytes: Bytes {
                bytes_logical: 10,
                bytes_reclaimable: 10,
                estimate: false,
            },
            reason_key: "rule.go.build-cache.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        };
        let plan = Plan::new(
            Os::Linux,
            created,
            vec![PlanItem {
                item,
                action: PlanAction::Trash,
            }],
        );
        self.store.save_plan(&plan).unwrap();
        plan
    }

    fn approve(&self, plan: &Plan) {
        let now = Timestamp::from_unix_ms(now_ms());
        self.store
            .save_approval(&Approval::new(
                plan.plan_hash.clone(),
                ApprovedBy::Tty,
                now,
                plan.expires_at,
            ))
            .unwrap();
    }

    fn run_record(&self, plan: &Plan, id: &str, status: RunStatus) {
        let mut run = Run::new(
            RunId(id.into()),
            plan.plan_hash.clone(),
            Timestamp::from_unix_ms(now_ms()),
        );
        run.status = status;
        self.store.save_run(&run).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

fn status(h: &Home, plan: &Plan) -> (Option<i32>, serde_json::Value) {
    let out = h.run(&["agent", "status", plan.plan_hash.as_str()]);
    (out.status.code(), json(&out))
}

#[test]
fn pending_approval_exits_75() {
    let h = Home::new("pending");
    let plan = h.plan("a", 0);
    let (code, v) = status(&h, &plan);
    assert_eq!(code, Some(75));
    assert_eq!(v["schema"], "kitx9-sweep/status@2");
    assert_eq!(v["state"], "pending_approval");
    assert_eq!(v["plan_hash"], plan.plan_hash.as_str());
    assert_eq!(v["expires_at"], plan.expires_at.unix_ms());
    assert!(v.get("approved_at").is_none() && v.get("run_id").is_none());
    let next = v["next"].as_str().unwrap();
    assert!(
        next.contains(&format!("kitx9-sweep approve {}", plan.plan_hash)),
        "{next}"
    );
}

#[test]
fn approved_exits_0_and_names_the_approval() {
    let h = Home::new("approved");
    let plan = h.plan("a", 0);
    h.approve(&plan);
    let (code, v) = status(&h, &plan);
    assert_eq!(code, Some(0));
    assert_eq!(v["state"], "approved");
    assert_eq!(v["approved_by"], "tty");
    assert!(v["approved_at"].is_i64());
    assert!(v["next"].as_str().unwrap().contains("agent apply"));
}

#[test]
fn applied_partly_applied_and_undone_exit_0_with_the_run() {
    for (run_status, state) in [
        (RunStatus::Completed, "applied"),
        (RunStatus::Partial, "partly_applied"),
        (RunStatus::Undone, "undone"),
    ] {
        let h = Home::new(state);
        let plan = h.plan("a", 0);
        h.approve(&plan);
        h.run_record(&plan, "run-1", run_status);
        let (code, v) = status(&h, &plan);
        assert_eq!(code, Some(0), "{state}");
        assert_eq!(v["state"], state);
        assert_eq!(v["run_id"], "run-1");
    }
}

#[test]
fn expired_and_unknown_plans_exit_1_with_their_code() {
    let h = Home::new("errors");
    let old = h.plan("old", 25 * HOUR_MS);
    let out = h.run(&["agent", "status", old.plan_hash.as_str()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "plan_expired");

    let out = h.run(&["agent", "status", &"0".repeat(64)]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "not_found");

    let out = h.run(&["agent", "status", "not-a-hash"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn an_applied_plan_past_its_expiry_is_still_applied() {
    let h = Home::new("old-applied");
    let plan = h.plan("old", 25 * HOUR_MS);
    h.run_record(&plan, "run-1", RunStatus::Completed);
    let (code, v) = status(&h, &plan);
    assert_eq!((code, v["state"].as_str()), (Some(0), Some("applied")));
}

#[test]
fn plan_file_target_reports_the_same_state() {
    let h = Home::new("file");
    let plan = h.plan("a", 0);
    let file = h.dir.join("plan.json");
    std::fs::write(&file, serde_json::to_vec_pretty(&plan).unwrap()).unwrap();
    let out = h.run(&["agent", "status", "--plan", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(75));
    assert_eq!(json(&out)["state"], "pending_approval");

    // An edited plan file no longer matches its hash.
    let edited = std::fs::read_to_string(&file)
        .unwrap()
        .replace("/nonexistent/a", "/nonexistent/b");
    std::fs::write(&file, edited).unwrap();
    let out = h.run(&["agent", "status", "--plan", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "plan_hash_mismatch");

    let missing = h.dir.join("missing.json");
    let out = h.run(&["agent", "status", "--plan", missing.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "not_found");
}

#[test]
fn without_a_plan_it_lists_recent_plans_and_runs_and_changes_nothing() {
    let h = Home::new("recent");
    let empty = h.run(&["agent", "status"]);
    assert_eq!(empty.status.code(), Some(0));
    let v = json(&empty);
    assert_eq!(v["schema"], "kitx9-sweep/status@2");
    assert_eq!(
        (
            v["plans"].as_array().unwrap().len(),
            v["runs"].as_array().unwrap().len()
        ),
        (0, 0)
    );

    let a = h.plan("a", 2 * HOUR_MS);
    let b = h.plan("b", 0);
    h.approve(&b);
    h.run_record(&a, "run-1", RunStatus::Completed);
    let before = tree(&h.dir);
    let out = h.run(&["agent", "status"]);
    assert_eq!(out.status.code(), Some(0));
    let v = json(&out);
    let plans = v["plans"].as_array().unwrap();
    assert_eq!(plans.len(), 2);
    // Newest first.
    assert_eq!(plans[0]["plan_hash"], b.plan_hash.as_str());
    assert_eq!(plans[0]["state"], "approved");
    assert_eq!(plans[1]["state"], "applied");
    assert_eq!(v["runs"][0]["run_id"], "run-1");
    assert_eq!(v["runs"][0]["status"], "completed");
    assert_eq!(tree(&h.dir), before, "status is read-only");
}

#[test]
fn next_text_follows_the_language() {
    let h = Home::new("lang");
    let plan = h.plan("a", 0);
    let en = h.run(&["agent", "status", plan.plan_hash.as_str()]);
    let vi = h.run(&["--lang", "vi", "agent", "status", plan.plan_hash.as_str()]);
    assert_eq!(vi.status.code(), Some(75));
    assert_ne!(json(&en)["next"], json(&vi)["next"]);
}

/// Every file under `dir` with its size, to prove a command wrote nothing.
fn tree(dir: &Path) -> Vec<(PathBuf, u64)> {
    fn walk(dir: &Path, out: &mut Vec<(PathBuf, u64)>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((p, len));
            }
        }
    }
    let mut out = vec![];
    walk(dir, &mut out);
    out.sort();
    out
}
