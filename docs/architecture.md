# Architecture

kitx9-sweep is a disk cleaner built for AI agents and humans alike. One Rust
engine does all scanning, planning, approval and execution; every surface is
a thin shell around it and gives the same result for the same input.

## Layers

Dependencies point inward only (see [ADR 0001](adr/0001-layering.md)).

```text
  entry points     kitx9-sweep-cli (bin)      kitx9-sweep-mcp      apps/desktop (Tauri)
                          │                        │                    │
                          └──────────────┬─────────┴────────────────────┘
                                         ▼
  adapters         kitx9-sweep-platform ──► kitx9-sweep-engine    use cases + port traits
                   (macos/ windows/ linux/)        │
                                                   ▼
  pure data                                kitx9-sweep-rules     rule TOML + protected list
                                                   │
                                                   ▼
                                           kitx9-sweep-core      domain + JSON types, i18n
```

| Crate | Role | I/O |
|---|---|---|
| `kitx9-sweep-core` | Domain types (`Item`, `Risk`, `Category`, `RuleId`, `Plan`, `PlanHash`, `Approval`, `Run`), JSON output types with `serde` + `schemars`, exit codes, error codes, message catalogs | none |
| `kitx9-sweep-rules` | Rule file format, embedded rules, path templates, the hard protected list | none |
| `kitx9-sweep-engine` | Use cases (`scan`, `plan`, `approve`, `apply`, `undo`, `purge`, `policy`) and the port traits; in-memory fakes behind the `testing` feature | only through ports |
| `kitx9-sweep-platform` | Adapters implementing the ports, one module per OS, one file per port per OS | yes |
| `kitx9-sweep-mcp` | MCP server on stdio (agent subset) | stdio |
| `kitx9-sweep-cli` | The `kitx9-sweep` binary: human commands, `agent …`, `policy show`/`policy auto on|off`, TUI (feature `tui`) | yes |

## Ports

| Port | Purpose | macOS | Windows | Linux |
|---|---|---|---|---|
| `FileSystem` | Read-only walking with link-free metadata | `lstat`, `(st_dev, st_ino)` | volume serial + file index, `\\?\` long paths | `lstat`, `(st_dev, st_ino)` |
| `Trash` | Move to trash, restore, purge own items | `~/.Trash` | Recycle Bin | freedesktop trash |
| `ProcessProbe` | Directories held by running processes | `libproc` | Restart Manager | `/proc/*/fd`, `/proc/*/cwd` |
| `Scheduler` | Scheduled runs (not used yet) | LaunchAgent | Task Scheduler | systemd user timer |
| `Approver` | Interactive approval of plans, and of turning on or widening auto-approve | TTY/TUI/GUI, optional Touch ID | TTY/TUI/GUI, optional Windows Hello | TTY/TUI/GUI |
| `AuditLog` | Durable append-only `audit.jsonl` | common | common | common |
| `StateStore` | Plans, approvals, runs and the auto-approve policy in the state directory | common | common | common |
| `Clock` | Wall-clock time | common | common | common |
| `ToolRunner` | A tool's own cleanup and path-query commands, no shell | common | common | common |

Port contracts (in `crates/kitx9-sweep-engine/src/ports/`) are the source of
truth. The most important one: **no adapter ever follows a symlink, junction
or reparse point**, neither while scanning nor while acting.

The `Approver` is deliberately not part of `Ports`: only the `approve` use
case takes one, as an argument. Agent surfaces never construct one, so they
cannot approve by construction.

Surfaces reach the engine only through its use cases: `Engine::ports()` is
private to the engine crate, so no surface reads the store or writes an
approval around the engine's rules. Rules every surface shows have one
implementation there: a plan's status (`Engine::plan_status`), which scan
items a human may select (`Engine::selection_exclusions`, the `plannable`
flag of `item@5`) and planning exactly that selection
(`Engine::plan_selected`), wrong-code limits (`ApprovalAttempts`), and
"waiting for approval" as the `pending@1` document (`Engine::apply_or_pending`),
and whether the auto-approve policy covers a plan (`Engine::policy_coverage`).

## Auto-approve

A human may turn on an auto-approve policy once
([ADR 0010](adr/0010-auto-approve-policy.md)). When a plan has no approval
of its own, `apply` checks `policy.json`: if the policy is on and covers
every item (risk, native command, size), the run goes ahead and records
`approved_by: policy` with the policy hash; otherwise `apply` returns
`pending@1` with the reasons (`policy_gaps`). Turning it on or widening it
goes through an `Approver` with the policy's own 4-character code; turning
it off or narrowing it needs none; `agent policy` only reads it.

## Cross-platform rules

* Engine and rules never inspect the host OS. The platform crate reports the
  OS and supplies path variables (`{home}`, `{cache}`, `{config}`, `{data}`,
  `{temp}`, `{downloads}`, and on Windows `{app_data}`, `{local_app_data}`).
* Rules declare paths per OS: `paths.macos`, `paths.windows`, `paths.linux`.
  Templates always use `/`; expansion joins components natively.
* OS code lives only in `kitx9-sweep-platform/src/{macos,windows,linux,unix}/`,
  selected with `cfg(target_os)` (or `cfg(any(target_os = "macos", target_os = "linux"))`
  for `unix/`). Other targets fail with `compile_error!`.
* CI checks all three OSes ([workflow](../.github/workflows/ci.yml)); locally,
  `just check-all-targets` cross-checks Windows and Linux from any host.

## Data flow

```text
scan ──► plan (plan.json + plan_hash) ──► approve ──► apply --plan plan.json
                           (TTY / TUI / GUI, or auto-approve)   │
                                                                ├─ re-verify each item: identity, mtime,
                                                                │  size, not held, not a link, not protected
                                                                ├─ write audit record FIRST (stop on failure)
                                                                ├─ move to trash, or run the native command
                                                                └─ run id ──► undo <run-id>
                                                                          ──► purge (after retention)
```

* **Honest numbers.** Every item reports `bytes_logical`,
  `bytes_reclaimable` (hardlinks still referenced elsewhere removed) and
  `estimate` (clones or snapshots may share blocks). After `apply`, the
  report separates `freed_now` from `pending_trash`; only `purge` frees
  trashed bytes ([ADR 0004](adr/0004-trash-first-and-purge.md)).
* **Plans are immutable** and identified by `plan_hash`, blake3 over the
  canonical JSON of the plan ([ADR 0003](adr/0003-approval-model.md)).
* **Plans are language-neutral.** Items store message keys (`reason_key`,
  `cost_key`); output types render text in the selected language
  ([ADR 0005](adr/0005-i18n.md)).
* **Native cleanup commands** (`pnpm store prune`, `go clean -cache`, …) run
  through `ToolRunner`, are audited like any step, and are marked not
  undoable in the plan.

## State

Per-user state directory (`kitx9_sweep_platform::state_dir()`):

| OS | Location |
|---|---|
| macOS | `~/Library/Application Support/kitx9-sweep/` |
| Windows | `%LOCALAPPDATA%\kitx9-sweep\` |
| Linux | `$XDG_STATE_HOME/kitx9-sweep/` (default `~/.local/state/kitx9-sweep/`) |

It holds `plans/`, `approvals/`, `runs/`, `policy.json`, `settings.json` and `audit.jsonl`,
and is itself on the protected list. `settings.json` (`kitx9-sweep/settings@1`) holds the
user's project roots and exclusions; every exclusion is added to the protected list at scan,
plan and apply, and an unreadable file stops those steps instead of dropping exclusions. The CLI, MCP server and desktop app share it, so a plan an
agent creates is visible to every approval surface at once.

## Exit codes

Defined once in `kitx9_sweep_core::ExitCode`:

| Code | Meaning |
|---|---|
| 0 | Success |
| 1 | Error |
| 2 | Invalid command line |
| 3 | Partial: some items were skipped at re-verification |
| 75 | Waiting for human approval; retry later (`EX_TEMPFAIL`) |
| 77 | Missing permission, usually Full Disk Access (`EX_NOPERM`) |

Every failure prints a `kitx9-sweep/error@5` JSON document on stdout with a
stable `code` and a localized `message`.
