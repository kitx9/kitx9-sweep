#![no_main]

use kitx9_sweep_core::Os;
use kitx9_sweep_rules::{PathVars, Var, vars};
use libfuzzer_sys::fuzz_target;

fn vars_for(os: Os, trailing_slash: bool) -> PathVars {
    let suffix = if trailing_slash { "/" } else { "" };
    let mut pv = PathVars::new(os);
    match os {
        Os::Macos => {
            pv = pv
                .with(Var::Home, format!("/Users/user{suffix}"))
                .with(Var::Cache, format!("/Users/user/Library/Caches{suffix}"))
                .with(
                    Var::Config,
                    format!("/Users/user/Library/Application Support{suffix}"),
                )
                .with(
                    Var::Data,
                    format!("/Users/user/Library/Application Support{suffix}"),
                )
                .with(Var::Temp, format!("/var/folders/xx/yy/T{suffix}"));
        }
        Os::Windows => {
            pv = pv
                .with(Var::Home, format!("C:/Users/user{suffix}"))
                .with(Var::Cache, format!("C:/Users/user/AppData/Local{suffix}"))
                .with(
                    Var::Config,
                    format!("C:/Users/user/AppData/Roaming{suffix}"),
                )
                .with(Var::Data, format!("C:/Users/user/AppData/Local{suffix}"))
                .with(
                    Var::Temp,
                    format!("C:/Users/user/AppData/Local/Temp{suffix}"),
                )
                .with(
                    Var::AppData,
                    format!("C:/Users/user/AppData/Roaming{suffix}"),
                )
                .with(
                    Var::LocalAppData,
                    format!("C:/Users/user/AppData/Local{suffix}"),
                );
        }
        Os::Linux => {
            pv = pv
                .with(Var::Home, format!("/home/user{suffix}"))
                .with(Var::Cache, format!("/home/user/.cache{suffix}"))
                .with(Var::Config, format!("/home/user/.config{suffix}"))
                .with(Var::Data, format!("/home/user/.local/share{suffix}"))
                .with(Var::Temp, format!("/tmp{suffix}"));
        }
    }
    pv
}

fuzz_target!(|data: &[u8]| {
    let Ok(input) = std::str::from_utf8(data) else {
        return;
    };

    for os in Os::ALL {
        let valid = vars::validate(input, os);
        let empty = PathVars::new(os);
        let empty_res = vars::expand(input, &empty);
        if valid.is_err() {
            assert!(empty_res.is_err());
        }

        let full = vars_for(os, false);
        let full_res = vars::expand(input, &full);
        assert_eq!(valid.is_ok(), full_res.is_ok());

        let trailing = vars_for(os, true);
        let trailing_res = vars::expand(input, &trailing);
        assert_eq!(valid.is_ok(), trailing_res.is_ok());
    }

    if let Some((val, template)) = input.split_once('\0') {
        for os in Os::ALL {
            let custom = PathVars::new(os)
                .with(Var::Home, val)
                .with(Var::Cache, val)
                .with(Var::Config, val)
                .with(Var::Data, val)
                .with(Var::Temp, val)
                .with(Var::AppData, val)
                .with(Var::LocalAppData, val);
            let _ = vars::expand(template, &custom);
        }
    }
});
