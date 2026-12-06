#![no_main]

use std::path::Path;
use std::sync::LazyLock;

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, ProtectedList, Var};
use libfuzzer_sys::fuzz_target;

struct OsFixture {
    os: Os,
    list: ProtectedList,
    roots: Vec<(&'static str, Vec<&'static str>)>,
}

static FIXTURES: LazyLock<[OsFixture; 3]> = LazyLock::new(|| {
    let mac_vars = PathVars::new(Os::Macos)
        .with(Var::Home, "/Users/user")
        .with(Var::Cache, "/Users/user/Library/Caches")
        .with(Var::Config, "/Users/user/Library/Application Support")
        .with(Var::Data, "/Users/user/Library/Application Support")
        .with(Var::Temp, "/var/folders/xx/yy/T");
    let mut mac_list = ProtectedList::embedded(&mac_vars).expect("embedded protected list");
    mac_list.add_path("/Users/user/Library/Application Support/kitx9-sweep");

    let win_vars = PathVars::new(Os::Windows)
        .with(Var::Home, "C:/Users/user")
        .with(Var::Cache, "C:/Users/user/AppData/Local")
        .with(Var::Config, "C:/Users/user/AppData/Roaming")
        .with(Var::Data, "C:/Users/user/AppData/Local")
        .with(Var::Temp, "C:/Users/user/AppData/Local/Temp")
        .with(Var::AppData, "C:/Users/user/AppData/Roaming")
        .with(Var::LocalAppData, "C:/Users/user/AppData/Local");
    let mut win_list = ProtectedList::embedded(&win_vars).expect("embedded protected list");
    win_list.add_path("C:/Users/user/AppData/Local/kitx9-sweep");

    let lin_vars = PathVars::new(Os::Linux)
        .with(Var::Home, "/home/user")
        .with(Var::Cache, "/home/user/.cache")
        .with(Var::Config, "/home/user/.config")
        .with(Var::Data, "/home/user/.local/share")
        .with(Var::Temp, "/tmp");
    let mut lin_list = ProtectedList::embedded(&lin_vars).expect("embedded protected list");
    lin_list.add_path("/home/user/.local/state/kitx9-sweep");

    [
        OsFixture {
            os: Os::Macos,
            list: mac_list,
            roots: vec![
                ("/Users/user/.ssh", vec!["Users", "user", ".ssh"]),
                ("/Users/user/.gnupg", vec!["Users", "user", ".gnupg"]),
                (
                    "/Users/user/Library/Keychains",
                    vec!["Users", "user", "Library", "Keychains"],
                ),
                (
                    "/Users/user/Library/Application Support/kitx9-sweep",
                    vec![
                        "Users",
                        "user",
                        "Library",
                        "Application Support",
                        "kitx9-sweep",
                    ],
                ),
            ],
        },
        OsFixture {
            os: Os::Windows,
            list: win_list,
            roots: vec![
                ("C:/Users/user/.ssh", vec!["C:", "Users", "user", ".ssh"]),
                (
                    "C:/Users/user/AppData/Roaming/Microsoft/Credentials",
                    vec![
                        "C:",
                        "Users",
                        "user",
                        "AppData",
                        "Roaming",
                        "Microsoft",
                        "Credentials",
                    ],
                ),
                (
                    "C:/Users/user/AppData/Local/kitx9-sweep",
                    vec!["C:", "Users", "user", "AppData", "Local", "kitx9-sweep"],
                ),
            ],
        },
        OsFixture {
            os: Os::Linux,
            list: lin_list,
            roots: vec![
                ("/home/user/.ssh", vec!["home", "user", ".ssh"]),
                (
                    "/home/user/.local/share/keyrings",
                    vec!["home", "user", ".local", "share", "keyrings"],
                ),
                (
                    "/home/user/.local/state/kitx9-sweep",
                    vec!["home", "user", ".local", "state", "kitx9-sweep"],
                ),
            ],
        },
    ]
});

fn is_win_drive(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

/// Independent lexical normaliser matching each OS's path rules.
fn normalize_path(raw: &str, os: Os) -> Vec<String> {
    let win = os == Os::Windows;
    let ci = matches!(os, Os::Macos | Os::Windows);
    let owned;
    let mut text = if win {
        owned = raw.replace('\\', "/");
        owned.as_str()
    } else {
        raw
    };
    if win {
        if let Some(rest) = text.strip_prefix("//?/") {
            text = rest;
        } else if let Some(rest) = text.strip_prefix("//./") {
            text = rest;
        }
    }

    let mut stack: Vec<String> = Vec::new();
    for (i, mut part) in text.split('/').enumerate() {
        if win && !(i == 0 && is_win_drive(part)) {
            part = part.split(':').next().unwrap_or("");
            if part != "." && part != ".." {
                part = part.trim_end_matches(['.', ' ']);
            }
        }
        match part {
            "" | "." => {}
            ".." => {
                let floor = usize::from(win && stack.first().is_some_and(|c| is_win_drive(c)));
                if stack.len() > floor {
                    stack.pop();
                }
            }
            comp => {
                if ci {
                    stack.push(comp.to_lowercase());
                } else {
                    stack.push(comp.to_owned());
                }
            }
        }
    }
    stack
}

fn is_under_root(norm_path: &[String], root_comps: &[&str], os: Os) -> bool {
    if norm_path.len() < root_comps.len() {
        return false;
    }
    let ci = matches!(os, Os::Macos | Os::Windows);
    root_comps
        .iter()
        .zip(norm_path)
        .all(|(r, p)| if ci { r.to_lowercase() == *p } else { *r == p })
}

fuzz_target!(|data: &[u8]| {
    let Ok(s) = std::str::from_utf8(data) else {
        return;
    };

    let idx = data.first().copied().unwrap_or(0) as usize;

    for fixture in FIXTURES.iter() {
        // 1. Arbitrary path string must never panic.
        let direct = fixture.list.check(Path::new(s));

        // 2. If the arbitrary string itself normalises under a protected root,
        // it must never be reported unprotected.
        let norm_s = normalize_path(s, fixture.os);
        for (_, root_comps) in &fixture.roots {
            if is_under_root(&norm_s, root_comps, fixture.os) {
                assert!(
                    direct.is_some(),
                    "path `{s}` normalised under {root_comps:?} on {} was reported unprotected",
                    fixture.os
                );
            }
        }

        // 3. Construct a path starting at a protected root + arbitrary suffix,
        // and verify it is protected whenever normalisation keeps it under the root.
        let (root_str, root_comps) = &fixture.roots[idx % fixture.roots.len()];
        let candidate = format!("{root_str}/{s}");
        let res = fixture.list.check(Path::new(&candidate));
        let norm_candidate = normalize_path(&candidate, fixture.os);
        if is_under_root(&norm_candidate, root_comps, fixture.os) {
            assert!(
                res.is_some(),
                "candidate `{candidate}` normalised under {root_comps:?} on {} was reported unprotected",
                fixture.os
            );
        }

        if fixture.os == Os::Windows {
            let win_root = root_str.replace('/', "\\");
            let win_candidate = format!(r"\\?\{win_root}\{s}");
            let win_res = fixture.list.check(Path::new(&win_candidate));
            let norm_win = normalize_path(&win_candidate, fixture.os);
            if is_under_root(&norm_win, root_comps, fixture.os) {
                assert!(
                    win_res.is_some(),
                    "windows candidate `{win_candidate}` normalised under {root_comps:?} was reported unprotected"
                );
            }
        }
    }
});
