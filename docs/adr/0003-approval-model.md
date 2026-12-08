# ADR 0003: Approval model, plan hash and exit code 75

* Status: accepted
* Date: 2026-12-06

## Context

Agents should be able to find and propose cleanups on their own, but a human
must approve anything destructive. The approval must bind to exactly what was
reviewed, and the agent needs an unambiguous "wait" signal.

## Decision

* **Plans are immutable** and identified by `plan_hash`: blake3 over the
  canonical JSON of the plan with the `plan_hash` field removed. Canonical
  JSON means object keys sorted by byte order, no insignificant whitespace,
  and `serde_json` encoding of scalars. Key order is sorted explicitly rather
  than relying on the map type of `serde_json::Value`. Item order is part of
  the plan. Plans expire after 24 hours. blake3 is built with its `pure`
  feature so every target builds without a C toolchain.
* Plans contain message keys, never rendered text, so the hash does not
  depend on the display language.
* **Approval records** `{plan_hash, by, at, expires_at}` are stored in the
  state directory. `by` is `tty`, `tui` or `gui`. There is no agent
  channel. A run the auto-approve policy let happen records `approved_by:
  policy` with the policy hash instead; see
  [ADR 0010](0010-auto-approve-policy.md).
* **TTY approval** requires an interactive stdin and retyping a 4-character
  confirmation code: the first four hex characters of the hash, uppercased.
* **Exit code 75** (`EX_TEMPFAIL`) from `apply` means "waiting for
  approval, retry later". Agents poll or ask the human; they do not treat it
  as a failure. The body is one document, `kitx9-sweep/pending@1`
  (`code: "pending_approval"`, the plan hash, the confirmation code, the
  command the human must run, and `policy_gaps`: why the auto-approve policy
  did not cover the plan); the same code is the `ErrorCode` value on every
  other surface.
* All exit codes (0, 1, 2, 3, 75, 77) are defined once, in
  `kitx9_sweep_core::ExitCode`.
* A golden test pins the hash of a sample plan. Changing the canonical form
  or a plan field invalidates stored approvals and requires a schema version
  bump.

## Amendment: one approval, one apply (2026-12-06)

* An approval is used up by the first apply of its plan. `apply` and
  `approve` refuse a plan that already has a run with
  `plan_already_applied` (exit 1). Every run counts except a failed one that
  trashed and ran nothing (it stopped before its first action, so the
  approval was never exercised). An undone run still counts: undo restores
  files, not the approval.
* The check fails closed: if any run file cannot be read, `apply` and
  `approve` refuse with `run_unreadable`, naming the file, rather than
  assume the plan was never applied. `runs` and `purge` skip unreadable runs
  and report them; `purge` deletes nothing for a run it could not read.
* An apply holds a per-plan OS file lock (`locks/<hash>.lock` in the state
  directory) from the used-up check until the run is saved. A second
  concurrent apply of the same plan is refused with `plan_apply_in_progress`.
  The OS releases the lock when the process dies, so a leftover lock file
  never blocks.
* `approve` and `apply` also check the plan against the engine's rules
  before anything else: a known schema version, every item's rule known,
  every item's path one its rule targets on this system, its category,
  risk and reason the rule's, every action exactly the one its rule gives,
  no two items for one directory or one inside another, and totals equal
  to the sum of the items. A plan file's hash is computed by whoever wrote the file, so
  it binds the approval to the content but does not vouch for it. Plans are
  `plan@3` (and `scan-record@3`): unknown fields are rejected.

## Amendment: auto-approve policy (2026-12-06)

A human may turn on an auto-approve policy once; `apply` then runs plans the
policy covers without a per-plan code. Turning it on or widening it needs
the policy's own code, typed by hand like a plan code; turning it off or
narrowing it needs none; agents can only read it. The rules above (used-up
plans, rules check, apply lock, re-verification) apply to policy runs too,
and a plan the policy approves must also match, item by item, what its
rules find on disk at apply time.
See [ADR 0010](0010-auto-approve-policy.md).

## Amendment: in-app confirmation in the desktop app (2026-12-08)

A plan the user builds and confirms in the desktop app's one-click clean is
approved without the typed code and recorded as `by: gui` with `method:
gui_confirm`. It holds only trash moves, and `user_data` items need an
explicit "checked first" confirmation. Plans made anywhere else still need the
code or the policy. See [ADR 0011](0011-in-app-confirmation.md).

## Consequences

* Editing a plan file in any way invalidates its approval.
* Running a plan again, even after `undo`, needs a new plan and a new
  approval.
* An agent can be given `Bash(kitx9-sweep agent *)` permission safely with
  respect to approvals: no agent command can produce one.
* A determined agent with a full shell can still fake a TTY; accepted in the
  threat model.
