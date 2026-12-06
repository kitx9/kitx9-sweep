# ADR 0010: Auto-approve policy

* Status: accepted
* Date: 2026-12-06

## Context

[ADR 0003](0003-approval-model.md) makes a human type a 4-character code for
every plan. In daily use that costs more time than it saves: most plans only
trash caches the owning tool rebuilds or downloads again. The owner decided
that a human may turn on auto-approve once, after which `apply` runs such
plans without asking, while the guard rails that matter stay on by default.

## Decision

### The document

`policy.json` in the state directory holds one `kitx9-sweep/policy@1`
document (core type `Policy`, schema `docs/reference/schemas/policy.json`):

| Field | Default | Meaning |
|---|---|---|
| `enabled` | `false` | Auto-approve on or off |
| `created_at` | | When this document was written |
| `approved_by` | | The human surface that wrote it: `tty`, `tui` or `gui` |
| `expires_at` | absent | After this instant the policy covers nothing |
| `allow_user_data` | `false` | Items of risk `user_data` may run without a code |
| `allow_native_commands` | `false` | Native cleanup commands (not undoable) may run without a code |
| `max_bytes` | absent | Largest plan one apply may run without a code |

Unknown fields are rejected. A missing file means off. A file that cannot be
read or parsed, or has another schema version, is `invalid` and treated as
off: it covers nothing (fail closed).

The **policy hash** is BLAKE3 over the canonical JSON of the whole document
(the same canonical form as plans). The **confirmation code** is different: the
first four hex characters, uppercased, of a BLAKE3 hash over the settings the
human agrees to (`enabled`, `allow_user_data`, `allow_native_commands`,
`max_bytes`, `expires_at`), in canonical JSON. It does not cover `created_at`
or `approved_by`, so every surface shows the same code for the same settings
(`Policy::confirmation_code`), and a code shown before a save is still right
when the saved document is stamped later. The policy hash identifies the
stored document in the audit log and on runs.

### Who may change it

* **Turning it on or widening it is human-only.** Widening is any change
  that lets more plans run without a code: enabling (also re-enabling after
  expiry or over an invalid file), allowing user data, allowing native
  commands, raising or removing `max_bytes`, extending or removing the
  expiry. It goes through an `Approver`, exactly like plan approval: the
  engine builds the new document, the approver (`Approver::request_policy`)
  shows it and the human types its code by hand. The engine stores it only
  when the approver answers for that exact hash. The CLI needs a terminal on
  stdin and stdout (`approval_needs_tty` otherwise), and wrong codes count in
  `ApprovalAttempts` under the key `policy` (three per process, then
  `ApprovalLocked` until the surface restarts).
* **Turning it off or narrowing it needs no code** and is allowed from any
  human surface (`Engine::narrow_policy`, `Engine::turn_off_policy`). The
  engine refuses a widening sent down this path with
  `policy_needs_approval`.
* **Agents can only read it.** `kitx9-sweep agent policy` prints the
  `policy-status@1` JSON and takes no arguments. There is no agent command
  and no MCP tool that writes the policy; the MCP crate's banned-names test
  lists `set_policy`, `narrow_policy`, `turn_off_policy`, `propose_policy`
  and `policy_auto`.

Every change writes its audit record (`policy_approved` with the hash and
surface, or `policy_narrowed`) before `policy.json` is replaced; if the
audit write fails nothing changes.

### What it covers

When `apply` finds no valid human approval for a plan, it checks the policy.
The policy covers the plan when:

* it is enabled and not expired;
* every item's risk is `regenerable` or `redownload`, or `user_data` when
  allowed (`protected` never);
* no item runs a native command, unless allowed;
* the plan total (the larger of its logical and reclaimable bytes) is at
  most `max_bytes`, when set;
* every item is what its rule finds on disk now. The engine derives each
  item again through its rule, as a scan would: the rule must resolve to
  the item's path (wildcards listed without following links), the fresh
  measurement must not be held, protected, younger than the rule's minimum
  age or contain another rule's path, it must name the same object (device,
  inode, size, mtime), its sizes must be no larger than the plan says, and
  category, risk and reason must be the rule's. No two items may be one
  directory or one inside the other. Nobody reads a plan the policy
  approves, so its file values are not trusted.

If it covers the plan, `apply` runs as if approved. It writes an audit
record `plan_approved` with `by: "policy"` and the `policy_hash` before the
`run_started` record, and the run records `approved_by: "policy"`,
`policy_hash` and `auto: true` (`run@4`). No approval record is stored: the
policy is evaluated at every apply, so turning it off takes effect at once.

If it does not, `apply` returns the existing `pending@1` document (exit 75)
with a new list, `policy_gaps`, of `{code, message}`: `policy_off`,
`policy_expired`, `policy_invalid`, `user_data_item`, `protected_item`,
`native_command_item`, `over_max_bytes`, `item_not_from_rule`. Messages follow `--lang` (en, vi).
`pending@1` keeps its version: the list is additive. Exit codes do not
change.

### What stays

Everything else in ADR 0003 and ADR 0004 still applies to policy runs:
protected items and held paths never enter a plan and are re-checked before
every action; the plan must match the rules (for every apply: each item's
path is one its rule targets on this system, with the rule's category, risk
and reason); one approval (here, one
policy decision) is used up by the first run of a plan; the per-plan apply
lock; trash first; purging before 72 hours is human-only.

### Engine API (for surfaces)

* `Engine::policy_status()` → `PolicyStatus { state, policy }`;
  `.view(lang)` gives the `PolicyStateView` that `agent status`,
  `doctor`-adjacent views and `policy show` print.
* `Engine::propose_policy(&settings, by)` → the document that would be
  stored and whether it `widens`.
* `Engine::set_policy(&settings, by, &approver)` and
  `Engine::set_policy_with_attempts(&attempts, …)` for any change (asks the
  approver only when it widens).
* `Engine::narrow_policy(&settings, by)`, `Engine::turn_off_policy(by)`
  without a code.
* `Engine::policy_coverage(&plan)` → the policy hash, or the gaps.
* `EngineError::pending(lang)` and `PendingApproval::localized(lang)` render
  the gaps; `Engine::apply_or_pending` renders them in English.

### Versions

`policy@1` and `policy-status@1` are new. `run@4` adds `approved_by`,
`policy_hash` and `auto`. `audit@3` adds `policy_hash` to `plan_approved`,
`by` to `policy_approved`, and `policy_narrowed`. `status@2` adds
`auto_approve`. `doctor@2` adds the `auto_approve` check. `error@5` adds
`invalid_policy` and `policy_needs_approval`. `ApprovedBy` is now a plain
enum (`tty`, `tui`, `gui`, `policy`): the earlier `policy:<hash>` form was
never written, since policies were not implemented. The planned
`policy.toml` with scheduled `policy run` is replaced by this design; the
`Scheduler` port stays for later.

## Consequences

* After one human decision, an agent's `apply` of a cache-only plan runs
  without a human in the loop. The damage a wrong plan can do is bounded by
  the risk filter, the protected list, re-verification, the size limit and
  the trash (`undo` works as for any run).
* Turning auto-approve on is as hard to fake as approving a plan, and no
  harder: a process with a full shell can fake a TTY or write
  `policy.json`, as it can write an approval. A forged policy covers every
  later plan within its limits, not one plan; see the threat model.
* `runs`, `agent status` and the audit log show `policy` as the approver, so
  every automatic run can be told apart from a human one.
