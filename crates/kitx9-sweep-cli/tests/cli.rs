//! End-to-end tests of the `kitx9-sweep` binary contract: exit codes, JSON
//! errors and language selection.

use std::process::{Command, Output};

use kitx9_sweep_core::Lang;
use kitx9_sweep_core::i18n;

fn run(args: &[&str], env: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kitx9-sweep"));
    cmd.args(args)
        .env_remove("KITX9_SWEEP_LANG")
        // Point the config at a file that does not exist unless a test sets it.
        .env("KITX9_SWEEP_CONFIG", "/nonexistent/kitx9-sweep/config.toml");
    for (k, v) in env {
        cmd.env(k, v);
    }
    cmd.output().expect("binary runs")
}

fn json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout is not JSON ({e}): {}",
            String::from_utf8_lossy(&out.stdout)
        )
    })
}

#[test]
fn help_and_version_exit_zero() {
    let out = run(&["--help"], &[]);
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8_lossy(&out.stdout);
    for cmd in [
        "scan",
        "plan",
        "explain",
        "approve",
        "apply",
        "runs",
        "undo",
        "purge",
        "policy",
        "doctor",
        "emergency",
        "mcp",
        "agent",
    ] {
        assert!(help.contains(cmd), "help lists {cmd}");
    }
    assert!(help.contains(&i18n::text(Lang::En, "cli.cmd.scan")));
    assert_eq!(run(&["--version"], &[]).status.code(), Some(0));
}

#[test]
fn usage_errors_exit_two() {
    assert_eq!(run(&["no-such-command"], &[]).status.code(), Some(2));
    assert_eq!(run(&["--lang", "fr", "doctor"], &[]).status.code(), Some(2));
    assert_eq!(
        run(&["apply"], &[]).status.code(),
        Some(2),
        "missing --plan"
    );
    assert_eq!(run(&[], &[]).status.code(), Some(2), "no command");
}

#[cfg(feature = "tui")]
#[test]
fn tui_refuses_to_start_without_a_terminal() {
    let out = run(&["tui"], &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = json(&out);
    assert_eq!(v["schema"], "kitx9-sweep/error@6");
    assert_eq!(v["code"], "invalid_arguments");
    let detail = i18n::text(Lang::En, "tui.not_tty");
    assert!(v["message"].as_str().unwrap().contains(&detail), "{v}");
}

#[test]
fn unimplemented_commands_print_json_error_and_exit_one() {
    let cases: &[(&[&str], &str)] = &[(&["emergency"], "emergency"), (&["mcp"], "mcp")];
    for (args, name) in cases {
        let out = run(args, &[]);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let v = json(&out);
        assert_eq!(v["schema"], "kitx9-sweep/error@6", "{args:?}");
        assert_eq!(v["code"], "not_implemented", "{args:?}");
        assert_eq!(v["exit_code"], 1);
        let expected = i18n::format(Lang::En, "error.not_implemented", &[("command", name)]);
        assert_eq!(v["message"], expected, "{args:?}");
    }
}

/// Runs with an empty, throwaway home so nothing real is scanned or stored.
fn run_isolated(args: &[&str]) -> (Output, std::path::PathBuf) {
    let home = std::env::temp_dir().join(format!(
        "kitx9-sweep-cli-test-{}-{}",
        std::process::id(),
        args.join("_").replace(['/', '\\', ':'], "")
    ));
    std::fs::create_dir_all(&home).unwrap();
    let h = home.to_str().unwrap().to_owned();
    let out = run(
        args,
        &[
            ("HOME", &h),
            ("USERPROFILE", &h),
            ("LOCALAPPDATA", &h),
            ("APPDATA", &h),
            ("XDG_STATE_HOME", &h),
            ("XDG_CACHE_HOME", &h),
            ("XDG_CONFIG_HOME", &h),
            ("XDG_DATA_HOME", &h),
            ("TMPDIR", &h),
            ("TEMP", &h),
        ],
    );
    (out, home)
}

#[test]
fn plan_with_nothing_to_clean_is_empty_json_and_agent_plan_is_json() {
    for args in [&["plan", "--json"][..], &["agent", "plan"][..]] {
        let (out, home) = run_isolated(args);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let v = json(&out);
        assert_eq!(v["schema"], "kitx9-sweep/plan-view@5");
        assert_eq!(v["totals"]["items"], 0);
        assert_eq!(v["items"].as_array().unwrap().len(), 0);
        let _ = std::fs::remove_dir_all(home);
    }
}

#[test]
fn plan_rejects_bad_arguments_and_explain_reports_unknown_paths() {
    let (out, home) = run_isolated(&["plan", "--free", "lots"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(json(&out)["code"], "invalid_arguments");
    let _ = std::fs::remove_dir_all(home);

    let (out, home) = run_isolated(&["explain", "/definitely/not/scanned"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(json(&out)["code"], "not_found");
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn apply_with_a_bad_target_prints_an_invalid_plan_error() {
    for args in [
        &["apply", "--plan", "plan.json"][..],
        &["agent", "apply", "--plan", "p.json"][..],
    ] {
        let out = run(args, &[]);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert_eq!(json(&out)["code"], "invalid_plan", "{args:?}");
    }
}

#[test]
fn language_precedence_flag_env_config_default() {
    let lang_of = |args: &[&str], env: &[(&str, &str)]| {
        let out = run(args, env);
        assert!(
            matches!(out.status.code(), Some(0 | 77)),
            "unexpected exit code: {:?}",
            out.status.code()
        );
        let v = json(&out);
        (
            v["lang"].as_str().unwrap().to_owned(),
            v["lang_source"].as_str().unwrap().to_owned(),
        )
    };
    let pair = |a: &str, b: &str| (a.to_owned(), b.to_owned());
    assert_eq!(lang_of(&["doctor", "--json"], &[]), pair("en", "default"));

    let dir = std::env::temp_dir().join(format!("kitx9-sweep-cli-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("config.toml");
    std::fs::write(&config, "lang = \"vi\"\n").unwrap();
    let config = config.to_str().unwrap();

    assert_eq!(
        lang_of(&["doctor", "--json"], &[("KITX9_SWEEP_CONFIG", config)]),
        pair("vi", "config")
    );
    assert_eq!(
        lang_of(
            &["doctor", "--json"],
            &[("KITX9_SWEEP_CONFIG", config), ("KITX9_SWEEP_LANG", "en")]
        ),
        pair("en", "env")
    );
    assert_eq!(
        lang_of(
            &["--lang", "vi", "doctor", "--json"],
            &[("KITX9_SWEEP_LANG", "en")]
        ),
        pair("vi", "flag")
    );
    // The OS locale is ignored.
    assert_eq!(
        lang_of(
            &["doctor", "--json"],
            &[("LANG", "vi_VN.UTF-8"), ("LC_ALL", "vi_VN.UTF-8")]
        ),
        pair("en", "default")
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn json_text_follows_language_codes_do_not() {
    let out = run(&["--lang", "vi", "emergency"], &[]);
    let v = json(&out);
    assert_eq!(v["code"], "not_implemented");
    assert_eq!(
        v["message"],
        i18n::format(
            Lang::Vi,
            "error.not_implemented",
            &[("command", "emergency")]
        )
    );
}

#[test]
fn purge_now_without_tty_is_refused() {
    let out = run(&["purge", "--purge-now"], &[]);
    assert_eq!(out.status.code(), Some(1));
    let v = json(&out);
    assert_eq!(v["schema"], "kitx9-sweep/error@6");
    assert_eq!(v["code"], "purge_needs_tty");
    assert_eq!(v["exit_code"], 1);
    assert!(v["message"].as_str().unwrap().contains("72 hours"), "{v}");
}

#[test]
fn runs_show_help_exits_zero() {
    let out = run(&["runs", "show", "--help"], &[]);
    assert_eq!(out.status.code(), Some(0));
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("RUN_ID"), "{help}");
}

/// Builds a temp home holding a Go build cache; returns (home, go-build dir).
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn fixture_home(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let home = std::env::temp_dir().join(format!("kitx9-sweep-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    let cache = if cfg!(target_os = "macos") {
        home.join("Library/Caches/go-build")
    } else {
        home.join(".cache/go-build")
    };
    std::fs::create_dir_all(cache.join("sub")).unwrap();
    std::fs::write(cache.join("a"), vec![0u8; 5000]).unwrap();
    std::fs::write(cache.join("sub/b"), vec![0u8; 10]).unwrap();
    (home, cache)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn scan_env(home: &std::path::Path) -> Vec<(&'static str, String)> {
    let h = home.display().to_string();
    vec![
        ("HOME", h.clone()),
        ("XDG_CACHE_HOME", format!("{h}/.cache")),
        ("TMPDIR", format!("{h}/tmp")),
    ]
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn run_scan(args: &[&str], home: &std::path::Path) -> Output {
    let env = scan_env(home);
    let refs: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
    run(args, &refs)
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn scan_json_prints_the_report() {
    let (home, cache) = fixture_home("json");
    for args in [&["scan", "--json"][..], &["agent", "scan"][..]] {
        let out = run_scan(args, &home);
        assert_eq!(out.status.code(), Some(0), "{args:?}");
        let v = json(&out);
        assert_eq!(v["schema"], "kitx9-sweep/scan@5");
        let item = v["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["path"] == cache.to_str().unwrap())
            .expect("go build cache listed");
        assert_eq!(item["rule"], "go.build-cache");
        assert_eq!(item["bytes_logical"], 5010);
        assert_eq!(item["selected"], true);
        assert_eq!(item["schema"], "kitx9-sweep/item@5");
        assert_eq!(item["plannable"], true);
        assert!(item.get("exclusion").is_none());
        assert!(v["totals"]["bytes_logical"].as_u64().unwrap() >= 5010);
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
#[test]
fn scan_table_groups_by_category_with_totals() {
    let (home, cache) = fixture_home("table");
    let out = run_scan(&["--lang", "en", "scan"], &home);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Go (1)"), "{text}");
    assert!(text.contains(cache.to_str().unwrap()), "{text}");
    assert!(text.contains("[selected]"), "{text}");
    assert!(text.contains("Items: 1"), "{text}");
    assert!(text.contains("Logical size:"), "{text}");
    assert!(text.contains("Reclaimable:"), "{text}");
    let _ = std::fs::remove_dir_all(&home);
}

#[test]
fn doctor_json_and_human_include_checks() {
    let out = run(&["doctor", "--json"], &[]);
    assert!(
        matches!(out.status.code(), Some(0 | 77)),
        "unexpected exit code: {:?}",
        out.status.code()
    );
    let v = json(&out);
    assert_eq!(v["schema"], "kitx9-sweep/doctor@2");
    let checks = v["checks"].as_array().expect("checks is an array");
    assert!(
        checks.len() >= 2,
        "at least state_dir and home_volume checks"
    );
    let codes: Vec<&str> = checks.iter().map(|c| c["code"].as_str().unwrap()).collect();
    assert!(codes.contains(&"state_dir_writable"));
    assert!(codes.contains(&"home_volume_space"));
    assert!(codes.contains(&"auto_approve"));
    for check in checks {
        assert!(check["status"].is_string());
        assert!(check["message"].is_string());
    }

    let human = run(&["doctor"], &[]);
    assert_eq!(human.status.code(), out.status.code());
    let text_out = String::from_utf8_lossy(&human.stdout);
    assert!(text_out.contains("kitx9-sweep doctor"));
    assert!(text_out.contains("state_dir_writable"));
    assert!(text_out.contains("home_volume_space"));
}

#[cfg(unix)]
#[test]
fn apply_refuses_a_plan_file_that_is_a_link() {
    let dir = std::env::temp_dir().join(format!("kitx9-cli-link-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let real = dir.join("plan.json");
    std::fs::write(&real, "{}").unwrap();
    let link = dir.join("link.json");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let link = link.to_str().unwrap();
    for args in [
        &["apply", "--plan", link][..],
        &["agent", "apply", "--plan", link][..],
    ] {
        let out = run(args, &[]);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let v = json(&out);
        assert_eq!(v["code"], "invalid_plan", "{args:?}");
        assert!(
            v["message"]
                .as_str()
                .unwrap()
                .contains("refusing to follow link"),
            "{v}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}
