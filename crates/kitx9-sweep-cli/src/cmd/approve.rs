//! `kitx9-sweep approve <plan-hash|file>`: human-only approval.
//!
//! Approval needs an interactive terminal on both stdin and stdout and the
//! human retyping the plan's 4-character confirmation code (ADR 0003). There
//! is deliberately no flag that skips the prompt, and no agent command or MCP
//! tool reaches this handler.

use std::fs;
use std::io::{self, BufRead, BufReader, IsTerminal, Read, Write};
use std::path::Path;
use std::sync::Mutex;

use kitx9_sweep_core::i18n::{format, text};
use kitx9_sweep_core::{
    Approval, ApprovedBy, ErrorCode, ExitCode, Lang, Plan, PlanAction, PlanHash, Timestamp,
};
use kitx9_sweep_engine::ports::{ApprovalDecision, Approver, PortError, PortResult};
use kitx9_sweep_engine::{Engine, EngineError};

use crate::output::{self, human_size};

/// Plan files larger than this are refused unread.
const MAX_PLAN_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// What the user named on the command line.
#[derive(Debug)]
pub enum Target {
    /// A plan already in the state store.
    Hash(PlanHash),
    /// A plan read from a file.
    Plan(Box<Plan>),
}

pub fn run(engine: &Engine, target: &str, lang: Lang, json: bool) -> ExitCode {
    // Checked first, before any file or state is read.
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return output::error(lang, ErrorCode::ApprovalNeedsTty, &[]);
    }
    let target = match resolve(target) {
        Ok(t) => t,
        Err((code, detail)) => return output::error(lang, code, &[("detail", &detail)]),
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
                let now = engine.ports().clock.now();
                println!(
                    "{}",
                    format(
                        lang,
                        "approve.approved",
                        &[
                            ("hash", approval.plan_hash.as_str()),
                            ("duration", &duration(now, approval.expires_at)),
                        ],
                    )
                );
            }
            ExitCode::Success
        }
        Err(e) => engine_error(lang, &e),
    }
}

fn engine_error(lang: Lang, e: &EngineError) -> ExitCode {
    output::error(lang, e.code(), &[("detail", &e.to_string())])
}

/// A full plan hash: 64 lowercase hex characters.
pub fn is_plan_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// An existing path is a plan file; otherwise the argument must be a full
/// plan hash. Links are never followed.
pub fn resolve(target: &str) -> Result<Target, (ErrorCode, String)> {
    let path = Path::new(target);
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err((
                    ErrorCode::InvalidPlan,
                    format!("refusing to follow link {target}"),
                ));
            }
            if !meta.is_file() {
                return Err((ErrorCode::InvalidPlan, format!("{target} is not a file")));
            }
            read_plan(path).map(|p| Target::Plan(Box::new(p)))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            if is_plan_hash(target) {
                Ok(Target::Hash(PlanHash(target.to_owned())))
            } else {
                Err((ErrorCode::NotFound, target.to_owned()))
            }
        }
        Err(e) => Err(io_error(target, &e)),
    }
}

fn read_plan(path: &Path) -> Result<Plan, (ErrorCode, String)> {
    let shown = path.display().to_string();
    let file = fs::File::open(path).map_err(|e| io_error(&shown, &e))?;
    let mut bytes = Vec::new();
    file.take(MAX_PLAN_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| io_error(&shown, &e))?;
    if bytes.len() as u64 > MAX_PLAN_FILE_BYTES {
        return Err((ErrorCode::InvalidPlan, format!("{shown} is too large")));
    }
    serde_json::from_slice(&bytes).map_err(|e| (ErrorCode::InvalidPlan, e.to_string()))
}

fn io_error(target: &str, e: &io::Error) -> (ErrorCode, String) {
    let code = if e.kind() == io::ErrorKind::PermissionDenied {
        ErrorCode::PermissionDenied
    } else {
        ErrorCode::Internal
    };
    (code, format!("{target}: {e}"))
}

/// Approves on an interactive terminal: shows the plan, then asks the human
/// to retype the confirmation code. Anything else, including end of input,
/// is a denial.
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
        if read == 0 || !line.trim().eq_ignore_ascii_case(&code) {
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
        &[("duration", &duration(now, plan.expires_at))],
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
                ("size", &human_size(p.item.bytes.bytes_reclaimable)),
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
            (
                "reclaimable",
                &human_size(plan.totals.bytes.bytes_reclaimable),
            ),
            ("logical", &human_size(plan.totals.bytes.bytes_logical)),
        ],
    ));
    out.push_str("\n\n");
    out
}

/// `now` to `until` as hours and minutes, e.g. `23 h 59 min`.
fn duration(now: Timestamp, until: Timestamp) -> String {
    let minutes = (until.unix_ms() - now.unix_ms()).max(0) / 60_000;
    format!("{} h {} min", minutes / 60, minutes % 60)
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
    fn summary_lists_items_actions_and_totals() {
        let s = render_summary(&plan(), NOW, Lang::En);
        assert!(s.contains("/home/u/.cache/a"));
        assert!(s.contains("pnpm store prune"));
        assert!(s.contains("24 h 0 min"));
        assert!(s.contains("2 items"), "{s}");
    }

    #[test]
    fn targets_are_hashes_or_existing_files() {
        let h = "ab".repeat(32);
        assert!(matches!(resolve(&h), Ok(Target::Hash(x)) if x.0 == h));
        assert!(matches!(
            resolve("/nonexistent/kitx9-sweep/plan.json"),
            Err((ErrorCode::NotFound, _))
        ));
        assert!(!is_plan_hash(&"AB".repeat(32)));
        assert!(!is_plan_hash("abcd"));
    }
}
