//! `policy show`, `policy auto on|off` and `agent policy` (ADR 0010).
//!
//! Turning auto-approve on, or widening it, is human-only: it needs an
//! interactive terminal on stdin and stdout and the human typing the new
//! policy's 4-character code, through the same [`TtyApprover`] as `approve`.
//! Turning it off or narrowing it needs no code. `agent policy` only reads.

use std::io::{self, BufReader, IsTerminal};

use kitx9_sweep_core::display;
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::output::PolicyView;
use kitx9_sweep_core::{
    ErrorCode, ExitCode, HumanSurface, Lang, Policy, PolicySettings, PolicyState, Timestamp,
};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::usecases::attempts::ApprovalAttempts;
use kitx9_sweep_engine::usecases::policy::PolicyStatus;

use crate::cli::{AutoCommand, AutoOnArgs, PolicyCommand};
use crate::cmd::approve::TtyApprover;
use crate::cmd::plan::{parse_age_days, parse_size};
use crate::output;

const DAY_MS: i64 = 24 * 3_600_000;

pub fn run(engine: &Engine, action: &PolicyCommand, lang: Lang, json: bool) -> ExitCode {
    match action {
        PolicyCommand::Show => {
            print_status(engine, &engine.policy_status(), None, lang, json);
            ExitCode::Success
        }
        PolicyCommand::Auto {
            action: AutoCommand::On(args),
        } => on(engine, args, lang, json),
        PolicyCommand::Auto {
            action: AutoCommand::Off,
        } => match engine.turn_off_policy(HumanSurface::Tty) {
            Ok(_) => {
                let note = text(lang, "policy.turned_off");
                print_status(engine, &engine.policy_status(), Some(note), lang, json);
                ExitCode::Success
            }
            Err(e) => output::engine_error(lang, &e),
        },
    }
}

/// `agent policy`: the policy as JSON. Read-only; there is no agent command
/// that changes it.
pub fn agent(engine: &Engine, lang: Lang) -> ExitCode {
    output::print_json(&PolicyView::new(engine.policy_status().view(lang)));
    ExitCode::Success
}

fn on(engine: &Engine, args: &AutoOnArgs, lang: Lang, json: bool) -> ExitCode {
    let settings = match settings(args, engine.now()) {
        Ok(s) => s,
        Err(detail) => {
            return output::error(lang, ErrorCode::InvalidArguments, &[("detail", &detail)]);
        }
    };
    let proposal = match engine.propose_policy(&settings, HumanSurface::Tty) {
        Ok(p) => p,
        Err(e) => return output::engine_error(lang, &e),
    };
    let result = if proposal.widens {
        // Same rule as `approve`: checked before anything is asked.
        if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
            return output::error(lang, ErrorCode::ApprovalNeedsTty, &[]);
        }
        let approver = TtyApprover::new(lang, BufReader::new(io::stdin()), io::stdout());
        // One process, one attempt: a wrong code ends the command.
        let attempts = ApprovalAttempts::default();
        engine.set_policy_with_attempts(&attempts, &settings, HumanSurface::Tty, &approver)
    } else {
        engine.narrow_policy(&settings, HumanSurface::Tty)
    };
    match result {
        Ok(policy) => {
            let hash = policy.hash().short();
            let key = if proposal.widens {
                "policy.turned_on"
            } else {
                "policy.narrowed"
            };
            let note = format(lang, key, &[("hash", &hash)]);
            print_status(engine, &engine.policy_status(), Some(note), lang, json);
            ExitCode::Success
        }
        Err(e) => output::engine_error(lang, &e),
    }
}

/// The settings `policy auto on` asks for. Flags left out keep the default
/// guard rails.
fn settings(args: &AutoOnArgs, now: Timestamp) -> Result<PolicySettings, String> {
    let expires_at = match args.expires.as_deref() {
        None => None,
        Some(s) => {
            let days = parse_age_days(s)?;
            if days == 0 {
                return Err(format!("invalid expiry `{s}` (examples: 30d, 2w)"));
            }
            Some(now.plus_ms(i64::from(days).saturating_mul(DAY_MS)))
        }
    };
    Ok(PolicySettings {
        enabled: true,
        expires_at,
        allow_user_data: args.allow_user_data,
        allow_native_commands: args.allow_native_commands,
        max_bytes: args.max_size.as_deref().map(parse_size).transpose()?,
    })
}

fn print_status(
    engine: &Engine,
    status: &PolicyStatus,
    note: Option<String>,
    lang: Lang,
    json: bool,
) {
    if json {
        output::print_json(&PolicyView::new(status.view(lang)));
        return;
    }
    if let Some(note) = note {
        println!("{note}");
    }
    print!("{}", render(status, engine.now(), lang, local_offset));
}

fn local_offset(ts: Timestamp) -> i64 {
    kitx9_sweep_platform::local_utc_offset_secs(ts)
}

/// `policy show`: the state in words, then the limits of an active or
/// expired policy.
pub fn render(
    status: &PolicyStatus,
    now: Timestamp,
    lang: Lang,
    tz: fn(Timestamp) -> i64,
) -> String {
    let mut out = format!("{}\n", text(lang, "policy.heading"));
    out.push_str(&text(lang, &status.state.label_key()));
    out.push('\n');
    if let Some(policy) = &status.policy
        && matches!(status.state, PolicyState::On | PolicyState::Expired)
    {
        out.push_str(&format(
            lang,
            "policy.document",
            &[
                ("hash", &policy.hash().short()),
                ("by", policy.approved_by.code()),
                (
                    "time",
                    &display::local_time(policy.created_at, tz(policy.created_at)),
                ),
            ],
        ));
        out.push('\n');
        out.push_str(&render_limits(policy, now, lang, tz));
    }
    out
}

/// The limits of `policy`, one per line, as shown before the code prompt
/// and by `policy show`.
pub fn render_limits(
    policy: &Policy,
    now: Timestamp,
    lang: Lang,
    tz: fn(Timestamp) -> i64,
) -> String {
    let mut lines = vec![text(lang, "policy.covers")];
    lines.push(text(
        lang,
        if policy.allow_user_data {
            "policy.user_data_allowed"
        } else {
            "policy.user_data_denied"
        },
    ));
    lines.push(text(
        lang,
        if policy.allow_native_commands {
            "policy.native_allowed"
        } else {
            "policy.native_denied"
        },
    ));
    lines.push(match policy.max_bytes {
        Some(max) => format(lang, "policy.max_bytes", &[("size", &display::size(max))]),
        None => text(lang, "policy.max_bytes_none"),
    });
    lines.push(match policy.expires_at {
        Some(at) => format(
            lang,
            "policy.expires",
            &[("time", &display::when(at, now, tz(at), lang))],
        ),
        None => text(lang, "policy.expires_never"),
    });
    lines.push(text(lang, "policy.always"));
    lines.iter().map(|l| format!("  {l}\n")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Timestamp = Timestamp::from_unix_ms(1_796_515_200_000);

    fn utc(_: Timestamp) -> i64 {
        0
    }

    fn args() -> AutoOnArgs {
        AutoOnArgs {
            allow_user_data: false,
            allow_native_commands: false,
            max_size: None,
            expires: None,
        }
    }

    #[test]
    fn flags_become_settings() {
        let s = settings(&args(), NOW).unwrap();
        assert_eq!(
            s,
            PolicySettings {
                enabled: true,
                ..PolicySettings::default()
            }
        );
        let s = settings(
            &AutoOnArgs {
                allow_user_data: true,
                allow_native_commands: true,
                max_size: Some("20G".into()),
                expires: Some("30d".into()),
            },
            NOW,
        )
        .unwrap();
        assert!(s.allow_user_data && s.allow_native_commands);
        assert_eq!(s.max_bytes, Some(20_000_000_000));
        assert_eq!(s.expires_at, Some(NOW.plus_hours(30 * 24)));
        for bad in ["0d", "soon"] {
            let a = AutoOnArgs {
                expires: Some(bad.into()),
                ..args()
            };
            assert!(settings(&a, NOW).is_err(), "{bad}");
        }
        let a = AutoOnArgs {
            max_size: Some("lots".into()),
            ..args()
        };
        assert!(settings(&a, NOW).is_err());
    }

    #[test]
    fn render_shows_state_and_limits_in_both_languages() {
        let policy = Policy::new(
            &PolicySettings {
                enabled: true,
                max_bytes: Some(1024),
                expires_at: Some(NOW.plus_hours(48)),
                ..PolicySettings::default()
            },
            NOW,
            HumanSurface::Tty,
        );
        let status = PolicyStatus {
            state: PolicyState::On,
            policy: Some(policy.clone()),
        };
        let en = render(&status, NOW, Lang::En, utc);
        assert!(en.contains(&text(Lang::En, "policy.state.on")), "{en}");
        assert!(en.contains(&policy.hash().short()));
        assert!(en.contains("User data items: not allowed"), "{en}");
        assert!(en.contains("1.0 KiB"), "{en}");
        assert!(en.contains("2026-12-08 00:00 +00:00"), "{en}");
        let vi = render(&status, NOW, Lang::Vi, utc);
        assert!(vi.contains(&text(Lang::Vi, "policy.state.on")));
        assert_ne!(en, vi);

        let off = PolicyStatus {
            state: PolicyState::Off,
            policy: None,
        };
        let s = render(&off, NOW, Lang::En, utc);
        assert!(s.contains(&text(Lang::En, "policy.state.off")));
        assert!(!s.contains("User data"));
    }
}
