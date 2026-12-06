//! Golden fixture for the scan engine, built in a temp dir at test time and
//! walked by the real Unix file system adapter.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use kitx9_sweep_core::Os;
use kitx9_sweep_engine::testing::{FakeProcessProbe, MemoryStateStore};
use kitx9_sweep_engine::usecases::scan::ScanRequest;
use kitx9_sweep_engine::{Engine, Ports};
use kitx9_sweep_rules::{PathVars, RuleSet, Var};

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("kitx9-golden-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        // Canonical so the engine's paths match what the file system reports.
        Self(p.canonicalize().unwrap())
    }
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const RULES: &str = r#"
[[rule]]
id = "tmp.claude"
category = "temp"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
paths.macos = ["{temp}/claude-*"]
paths.linux = ["{temp}/claude-*"]

[[rule]]
id = "mac.http"
category = "app-cache"
risk = "regenerable"
scope = "global"
reason_key = "rule.test.reason"
paths.macos = ["{home}/Library/HTTPStorages/*"]

[[rule]]
id = "node.pnpm-store"
category = "node"
risk = "redownload"
scope = "global"
reason_key = "rule.test.reason"
paths.macos = ["{home}/store"]
paths.linux = ["{home}/store"]
"#;

fn engine(os: Os, home: &Path, probe: Arc<FakeProcessProbe>) -> Engine {
    let vars = PathVars::new(os)
        .with(Var::Home, home)
        .with(Var::Temp, home.join("tmp"))
        .with(Var::Cache, home.join("cache"))
        .with(Var::Config, home.join("config"))
        .with(Var::Data, home.join("data"));
    // Real file system adapter; process probe and state are fakes.
    let mut ports: Ports = kitx9_sweep_platform::ports();
    ports.process = probe;
    ports.state = Arc::new(MemoryStateStore::new(home.join("state")));
    Engine::new(
        ports,
        RuleSet::from_sources([("golden.toml", RULES)]).unwrap(),
        vars,
    )
}

fn write(path: &Path, len: usize) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, vec![7u8; len]).unwrap();
}

#[test]
fn held_claude_dir_is_never_selected() {
    let tmp = TempDir::new("held");
    let held = tmp.path().join("tmp/claude-501");
    write(&held.join("session/log"), 10_000);
    let free = tmp.path().join("tmp/claude-free");
    write(&free.join("a"), 10_000);

    let probe = Arc::new(FakeProcessProbe::default());
    probe.hold(&held, 4242, "claude");
    let e = engine(Os::Linux, tmp.path(), probe);
    let items = e.scan(&ScanRequest::default()).unwrap();

    let held_item = items
        .iter()
        .find(|i| i.path.ends_with("claude-501"))
        .expect("held dir is reported");
    assert!(!held_item.selected);
    assert_eq!(held_item.held_by[0].pid, 4242);
    assert_eq!(held_item.bytes.bytes_logical, 0, "held dir is not walked");
    let free_item = items
        .iter()
        .find(|i| i.path.ends_with("claude-free"))
        .unwrap();
    assert!(free_item.selected);
    assert_eq!(free_item.bytes.bytes_logical, 10_000);
}

#[test]
fn directory_named_after_a_live_process_counts_as_held() {
    let tmp = TempDir::new("live");
    write(&tmp.path().join("tmp/claude-501/a"), 100);
    let probe = Arc::new(FakeProcessProbe::default());
    probe.add_process(99, "claude");
    let items = engine(Os::Linux, tmp.path(), probe)
        .scan(&ScanRequest::default())
        .unwrap();
    assert_eq!(items.len(), 1);
    assert!(!items[0].selected);
    assert!(!items[0].held_by.is_empty());
}

#[test]
fn http_storages_children_never_become_items() {
    let tmp = TempDir::new("http");
    for i in 0..79 {
        write(
            &tmp.path().join(format!("Library/HTTPStorages/app{i}/x")),
            10,
        );
    }
    let probe = Arc::new(FakeProcessProbe::default());
    let items = engine(Os::Macos, tmp.path(), probe)
        .scan(&ScanRequest::default())
        .unwrap();
    assert!(
        items.iter().all(|i| !i.path.contains("HTTPStorages")),
        "{items:#?}"
    );
}

#[test]
fn shared_pnpm_store_part_reports_zero_reclaimable() {
    let tmp = TempDir::new("pnpm");
    let store = tmp.path().join("store");
    write(&store.join("shared"), 8192);
    write(&store.join("only-in-store"), 8192);
    // node_modules (outside the item) holds a hardlink to `shared`.
    let nm = tmp.path().join("proj/node_modules");
    fs::create_dir_all(&nm).unwrap();
    fs::hard_link(store.join("shared"), nm.join("shared")).unwrap();

    let probe = Arc::new(FakeProcessProbe::default());
    let items = engine(Os::Linux, tmp.path(), probe)
        .scan(&ScanRequest::default())
        .unwrap();
    let item = items.iter().find(|i| i.path.ends_with("store")).unwrap();
    assert_eq!(item.bytes.bytes_logical, 16384);
    let only = fs::metadata(store.join("only-in-store")).unwrap();
    use std::os::unix::fs::MetadataExt;
    let dir_alloc = fs::symlink_metadata(&store).unwrap().blocks() * 512;
    assert_eq!(
        item.bytes.bytes_reclaimable,
        only.blocks() * 512 + dir_alloc,
        "the hardlinked file frees nothing"
    );
}

#[test]
fn links_are_never_followed() {
    let tmp = TempDir::new("link");
    let store = tmp.path().join("store");
    write(&store.join("a"), 100);
    let outside = tmp.path().join("outside");
    write(&outside.join("big"), 1_000_000);
    std::os::unix::fs::symlink(&outside, store.join("ln")).unwrap();
    let items = engine(Os::Linux, tmp.path(), Arc::new(FakeProcessProbe::default()))
        .scan(&ScanRequest::default())
        .unwrap();
    let item = items.iter().find(|i| i.path.ends_with("store")).unwrap();
    assert_eq!(item.bytes.bytes_logical, 100);
}
