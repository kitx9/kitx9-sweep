//! `kitx9-sweep approve <plan-hash|file>`: human-only approval.
//!
//! Approval needs an interactive terminal on both stdin and stdout and the
//! human retyping the plan's 4-character confirmation code (ADR 0003). There
//! is deliberately no flag that skips the prompt, and no agent command or MCP
//! tool reaches this handler.

use std::io::{self, BufRead, BufReader, IsTerminal, Write};
use std::sync::Mutex;

use kitx9_sweep_core::display::{duration, size};
use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{
    Approval, ApprovedBy, ErrorCode, ExitCode, Lang, Plan, PlanAction, Policy, Timestamp,
};
use kitx9_sweep_engine::Engine;
use kitx9_sweep_engine::ports::{
    ApprovalDecision, Approver, PolicyDecision, PortError, PortResult,
};

use crate::output;
use crate::plan_file::{Target, load_plan_target};

pub fn run(engine: &Engine, target: &str, lang: Lang, json: bool) -> ExitCode {
    // Checked first, before any file or state is read.
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return output::error(lang, ErrorCode::ApprovalNeedsTty, &[]);
    }
    let target = match load_plan_target(target) {
        Ok(t) => t,
        Err(e) => return output::engine_error(lang, &e),
    };
    let approver = TtyApprover::new(lang, BufReader::new(io::stdin()), io::stdout());
    let result = match &target {
        Target::Hash(hash) => engine.approve(hash, &approver),
        Target::Plan(plan) => engine.approve_plan(plan, &approver),
    };
    match result {
        Ok(approval) => {
            if json {
                output::print_json(&approval);
            } else {
                let now = engine.now();
                println!(
                    "{}",
                    format(
                        lang,
                        "approve.approved",
                        &[
                            ("hash", approval.plan_hash.as_str()),
                            ("duration", &duration(lang, now, approval.expires_at)),
                        ],
                    )
                );
            }
            ExitCode::Success
        }
        Err(e) => output::engine_error(lang, &e),
    }
}

/// Approves on an interactive terminal: shows the plan (or the proposed
/// auto-approve policy), then asks the human to retype the confirmation
/// code. Anything else, including end of input, is a denial.
pub struct TtyApprover<R, W> {
    lang: Lang,
    io: Mutex<(R, W)>,
}

impl<R, W> std::fmt::Debug for TtyApprover<R, W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TtyApprover")
            .field("lang", &self.lang)
            .finish_non_exhaustive()
    }
}

impl<R: BufRead + Send, W: Write + Send> TtyApprover<R, W> {
    pub fn new(lang: Lang, input: R, output: W) -> Self {
        Self {
            lang,
            io: Mutex::new((input, output)),
        }
    }

    #[cfg(test)]
    pub fn into_inner(self) -> (R, W) {
        self.io.into_inner().unwrap_or_else(|e| e.into_inner())
    }
}

impl<R: BufRead + Send, W: Write + Send> Approver for TtyApprover<R, W> {
    fn request(&self, plan: &Plan, now: Timestamp) -> PortResult<ApprovalDecision> {
        let lang = self.lang;
        let mut guard = self.io.lock().unwrap_or_else(|e| e.into_inner());
        let (input, out) = &mut *guard;
        let code = plan.plan_hash.confirmation_code();
        let io_err = |e: io::Error| PortError::Io(e.to_string());

        out.write_all(render_summary(plan, now, lang).as_bytes())
            .map_err(io_err)?;
        write!(
            out,
            "{}",
            format(lang, "approve.prompt", &[("code", &code)])
        )
        .map_err(io_err)?;
        out.flush().map_err(io_err)?;

        let mut line = String::new();
        let read = input.read_line(&mut line).map_err(io_err)?;
        if read == 0 || !plan.plan_hash.matches_code(&line) {
            if read == 0 {
                writeln!(out).map_err(io_err)?;
            }
            writeln!(out, "{}", text(lang, "approve.wrong_code")).map_err(io_err)?;
            out.flush().map_err(io_err)?;
            return Ok(ApprovalDecision::Denied);
        }
        Ok(ApprovalDecision::Approved(Approval::new(
            plan.plan_hash.clone(),
            ApprovedBy::Tty,
            now,
            plan.expires_at,
        )))
    }

    fn request_policy(
        &self,
        policy: &Policy,
        _current: Option<&Policy>,
        now: Timestamp,
    ) -> PortResult<PolicyDecision> {
        let lang = self.lang;
        let mut guard = self.io.lock().unwrap_or_else(|e| e.into_inner());
        let (input, out) = &mut *guard;
        let hash = policy.hash();
        let io_err = |e: io::Error| PortError::Io(e.to_string());

        writeln!(
            out,
            "{}",
            format(lang, "policy.proposed", &[("hash", hash.as_str())])
        )
        .map_err(io_err)?;
        out.write_all(
            crate::cmd::policy::render_limits(policy, now, lang, |ts| {
                kitx9_sweep_platform::local_utc_offset_secs(ts)
            })
            .as_bytes(),
        )
        .map_err(io_err)?;
        writeln!(out).map_err(io_err)?;
        write!(
            out,
            "{}",
            format(
                lang,
                "policy.prompt",
                &[("code", &policy.confirmation_code())]
            )
        )
        .map_err(io_err)?;
        out.flush().map_err(io_err)?;

        let mut line = String::new();
        let read = input.read_line(&mut line).map_err(io_err)?;
        if read == 0 || !policy.matches_code(&line) {
            if read == 0 {
                writeln!(out).map_err(io_err)?;
            }
            writeln!(out, "{}", text(lang, "policy.wrong_code")).map_err(io_err)?;
            out.flush().map_err(io_err)?;
            return Ok(PolicyDecision::Denied);
        }
        Ok(PolicyDecision::Approved(hash))
    }
}

/// The plan as shown before the confirmation prompt.
pub fn render_summary(plan: &Plan, now: Timestamp, lang: Lang) -> String {
    let mut out = String::new();
    out.push_str(&format(
        lang,
        "approve.title",
        &[("hash", plan.plan_hash.as_str())],
    ));
    out.push('\n');
    out.push_str(&format(
        lang,
        "approve.expires",
        &[("duration", &duration(lang, now, plan.expires_at))],
    ));
    out.push_str("\n\n");
    for p in &plan.items {
        let action = match &p.action {
            PlanAction::Trash => text(lang, "approve.action_trash"),
            PlanAction::NativeCommand { program, args } => {
                let mut command = program.clone();
                for a in args {
                    command.push(' ');
                    command.push_str(a);
                }
                format(lang, "approve.action_native", &[("command", &command)])
            }
        };
        out.push_str(&format(
            lang,
            "approve.item",
            &[
                ("size", &size(p.item.bytes.bytes_reclaimable)),
                ("risk", &text(lang, &p.item.risk.label_key())),
                ("path", &p.item.path),
                ("action", &action),
            ],
        ));
        out.push('\n');
    }
    out.push('\n');
    out.push_str(&format(
        lang,
        "approve.totals",
        &[
            ("items", &plan.totals.items.to_string()),
            ("reclaimable", &size(plan.totals.bytes.bytes_reclaimable)),
            ("logical", &size(plan.totals.bytes.bytes_logical)),
        ],
    ));
    out.push_str("\n\n");
    out
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use kitx9_sweep_core::{Bytes, Category, Item, ItemId, Os, PlanItem, Risk, RuleId};

    use super::*;

    const NOW: Timestamp = Timestamp::from_unix_ms(1_796_515_200_000);

    fn plan() -> Plan {
        let item = |path: &str| Item {
            id: ItemId::from_path(path),
            path: path.to_owned(),
            category: Category::Node,
            risk: Risk::Regenerable,
            rule: RuleId::new("node.pnpm-store").unwrap(),
            bytes: Bytes {
                bytes_logical: 2048,
                bytes_reclaimable: 1024,
                estimate: false,
            },
            reason_key: "rule.node.pnpm-store.reason".into(),
            cost_key: None,
            held_by: vec![],
            contains_protected: false,
            last_used_ms: None,
            identity: None,
            selected: true,
        };
        Plan::new(
            Os::Linux,
            NOW,
            vec![
                PlanItem {
                    item: item("/home/u/.cache/a"),
                    action: PlanAction::Trash,
                },
                PlanItem {
                    item: item("/home/u/.local/share/pnpm/store"),
                    action: PlanAction::NativeCommand {
                        program: "pnpm".into(),
                        args: vec!["store".into(), "prune".into()],
                    },
                },
            ],
        )
    }

    fn ask(input: &str) -> (ApprovalDecision, String) {
        let approver = TtyApprover::new(Lang::En, Cursor::new(input.to_owned()), Vec::new());
        let decision = approver.request(&plan(), NOW).unwrap();
        let (_, out) = approver.into_inner();
        (decision, String::from_utf8(out).unwrap())
    }

    #[test]
    fn right_code_approves_this_hash_as_tty() {
        let p = plan();
        let code = p.plan_hash.confirmation_code();
        for typed in [
            format!("{code}\n"),
            format!("  {}\r\n", code.to_lowercase()),
        ] {
            let (decision, out) = ask(&typed);
            let ApprovalDecision::Approved(a) = decision else {
                panic!("expected approval for {typed:?}");
            };
            assert_eq!(a.plan_hash, p.plan_hash);
            assert_eq!(a.by, ApprovedBy::Tty);
            assert!(out.contains(&code), "prompt shows the code");
            assert!(out.contains(p.plan_hash.as_str()), "summary shows the hash");
        }
    }

    #[test]
    fn wrong_or_missing_code_denies() {
        let code = plan().plan_hash.confirmation_code();
        let wrong = if code == "0000" { "1111" } else { "0000" };
        for typed in [
            format!("{wrong}\n"),
            String::new(),
            "\n".into(),
            "y\n".into(),
        ] {
            let (decision, out) = ask(&typed);
            assert_eq!(decision, ApprovalDecision::Denied, "{typed:?}");
            assert!(out.contains(&text(Lang::En, "approve.wrong_code")));
        }
        // The full hash is not the code either.
        let (decision, _) = ask(&format!("{}\n", plan().plan_hash));
        assert_eq!(decision, ApprovalDecision::Denied);
    }

    #[test]
    fn policy_prompt_needs_the_policy_code() {
        use kitx9_sweep_core::{HumanSurface, PolicySettings};

        let policy = Policy::new(
            &PolicySettings {
                enabled: true,
                ..PolicySettings::default()
            },
            NOW,
            HumanSurface::Tty,
        );
        let hash = policy.hash();
        let code = policy.confirmation_code();
        let ask = |typed: &str| {
            let approver = TtyApprover::new(Lang::En, Cursor::new(typed.to_owned()), Vec::new());
            let decision = approver.request_policy(&policy, None, NOW).unwrap();
            let (_, out) = approver.into_inner();
            (decision, String::from_utf8(out).unwrap())
        };
        let (decision, out) = ask(&format!(" {} \n", code.to_lowercase()));
        assert_eq!(decision, PolicyDecision::Approved(hash.clone()));
        assert!(out.contains(&code) && out.contains(hash.as_str()), "{out}");
        assert!(out.contains("User data items: not allowed"), "{out}");

        let wrong = if code == "0000" { "1111" } else { "0000" };
        for typed in [format!("{wrong}\n"), String::new(), "y\n".into()] {
            let (decision, out) = ask(&typed);
            assert_eq!(decision, PolicyDecision::Denied, "{typed:?}");
            assert!(out.contains(&text(Lang::En, "policy.wrong_code")));
        }
        // The plan's code scheme does not leak across: a plan code is not
        // the policy code (unless the hashes happen to share a prefix).
        let plan_code = plan().plan_hash.confirmation_code();
        if plan_code != code {
            assert_eq!(ask(&format!("{plan_code}\n")).0, PolicyDecision::Denied);
        }
    }

    #[test]
    fn summary_lists_items_actions_and_totals() {
        let s = render_summary(&plan(), NOW, Lang::En);
        assert!(s.contains("/home/u/.cache/a"));
        assert!(s.contains("pnpm store prune"));
        assert!(s.contains("24 h 0 min"));
        assert!(s.contains("2 items"), "{s}");
    }
}
