# ADR 0009: Human approval surfaces and confirmation lockout

* Status: accepted
* Date: 2026-12-06

## Context

[ADR 0003](0003-approval-model.md) establishes that only humans can approve
plans and that agent surfaces cannot. As interactive TUI and GUI surfaces were
added alongside the TTY command, each needed consistent safeguards against
accidental or automated confirmation.

## Decision

* Only human UI surfaces (`tty`, `tui`, `gui`) construct an `Approver` and
  record an approval with their respective `by` value.
* Agent surfaces (`kitx9-sweep agent …`, `kitx9-sweep-mcp`, and future SDKs)
  never construct an `Approver` and never expose an approval path.
* Every human surface displays the 4-character confirmation code and requires
  the user to type it by hand (no prefill; paste and drop are disabled in the
  GUI).
* Interactive surfaces (`tui` and `gui`) enforce a **3-wrong-code lockout per
  process** (tracked in-memory in the Rust backend for the GUI so reloading the
  web view cannot reset it; `tty` exits on failure). Both use the engine's one
  implementation, `ApprovalAttempts` with `Engine::approve_with_attempts`: an
  attempt is reserved atomically before the approver is asked, counted by the
  normalized plan hash, and given back when the failure was not a wrong code.

## Consequences

* All human surfaces enforce the same confirmation ritual and leave an audit
  trail identifying which surface approved (`tty`, `tui`, or `gui`).
* Guessing the 4-character hex code in a running TUI or desktop process is
  bounded to three attempts.

## Amendment: in-app confirmation (2026-12-08)

The desktop app's one-click clean approves the plan it builds from the user's
selection without the typed code, recording `method: gui_confirm` next to
`by: gui`. It cannot approve any other plan, leaves native commands out and
needs a "checked first" confirmation for `user_data` items. The code ritual
and lockout above still apply to every other plan, including the app's own
Approve page. See [ADR 0011](0011-in-app-confirmation.md).
