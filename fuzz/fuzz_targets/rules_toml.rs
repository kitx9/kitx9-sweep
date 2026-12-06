#![no_main]

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, ProtectedList, RuleSet, Var};
use libfuzzer_sys::fuzz_target;

fn sample_vars(os: Os) -> PathVars {
    let vars = PathVars::new(os);
    match os {
        Os::Macos => vars
            .with(Var::Home, "/Users/user")
            .with(Var::Cache, "/Users/user/Library/Caches")
            .with(Var::Config, "/Users/user/Library/Application Support")
            .with(Var::Data, "/Users/user/Library/Application Support")
            .with(Var::Temp, "/var/folders/xx/yy/T"),
        Os::Windows => vars
            .with(Var::Home, "C:/Users/user")
            .with(Var::Cache, "C:/Users/user/AppData/Local")
            .with(Var::Config, "C:/Users/user/AppData/Roaming")
            .with(Var::Data, "C:/Users/user/AppData/Local")
            .with(Var::Temp, "C:/Users/user/AppData/Local/Temp")
            .with(Var::AppData, "C:/Users/user/AppData/Roaming")
            .with(Var::LocalAppData, "C:/Users/user/AppData/Local"),
        Os::Linux => vars
            .with(Var::Home, "/home/user")
            .with(Var::Cache, "/home/user/.cache")
            .with(Var::Config, "/home/user/.config")
            .with(Var::Data, "/home/user/.local/share")
            .with(Var::Temp, "/tmp"),
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(src) = std::str::from_utf8(data) else {
        return;
    };

    if let Ok(set) = RuleSet::from_sources([("fuzz.toml", src)]) {
        for os in Os::ALL {
            let vars = sample_vars(os);
            for rule in set.for_os(os) {
                let _ = rule.expand_paths(&vars);
            }
        }
    }

    for os in Os::ALL {
        let vars = sample_vars(os);
        let _ = ProtectedList::from_source(src, &vars);
        if let Ok(mut list) = ProtectedList::embedded(&vars) {
            let _ = list.extend_from_user(src, &vars);
        }
    }
});
