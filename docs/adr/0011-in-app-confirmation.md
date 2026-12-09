# ADR 0011: In-app confirmation as human approval for GUI-built plans

* Status: accepted
* Date: 2026-12-08
* Amends: [ADR 0003](0003-approval-model.md) and
  [ADR 0009](0009-human-approval-surfaces.md), for the desktop app only

## Context

The desktop app is now aimed at people who are not developers: scan, look,
press Clean, undo if needed. Typing a 4-character code for a plan the user
just built in the same window adds a ritual without adding safety: the code
is on screen and is not a secret (threat model, control 2). The typed code
exists to stop an agent from applying a plan no human looked at. A plan the
user ticked and confirmed in the app has been looked at.

## Decision

* The desktop backend has one command, `clean_selected(item_ids,
  confirmed_check_first)`, that builds a plan from the ticked items of the
  latest scan, approves it and applies it in one step. Pressing Clean after
  the app's own confirmation is the human approval.
* The approval is recorded as `by: gui` with `method: gui_confirm`
  (`approval@2`). The `plan_approved` audit record (`audit@4`) and the run
  (`approval_method`, `run@5`, shown in `runs@3` and `run-detail@2`) carry the
  same marker, so a clean confirmed in the app is always distinguishable from
  a typed-code approval, which has no method.
* Limits of this path, enforced in the backend:
  * The engine accepts `gui_confirm` only with `by: gui` and only for a plan
    of trash moves, and lets it live for one minute. It means "clean now": if
    the apply does not start, no approval is left for another surface (such as
    `agent apply`) to use later.
  * Items of risk `user_data` ("Check first") need `confirmed_check_first`;
    otherwise nothing is planned and the error names them.
  * Native cleanup commands cannot be undone, so they are never in a plan
    built here. Such items are left out and returned as skipped; the user can
    still clean them through Settings, Developer tools (Plan and Approve, typed code).
  * Everything else is unchanged: the selection rules of `plan_selected`,
    the rules check, one approval one apply, re-verification at apply time,
    audit first and trash first. Trash and Undo are the safety net.
* Only the GUI process has this path. It is a Tauri command in
  `apps/desktop/src-tauri`, and its approver type exists only there.
  `kitx9-sweep agent …` and the MCP server still have no way to approve, and
  every plan made outside this command (by an agent, the CLI or the app's Plan
  page) still needs the typed code or the auto-approve policy
  ([ADR 0010](0010-auto-approve-policy.md)).

## End-user flow (2026-12-09)

Owner decision: end users never deal with plan and approve; that flow is for
agents (CLI and MCP) only. The desktop app is scan, tick, Clean, items go to the
Trash, Undo. A selection of only "Rebuilds itself" and "Downloads again" items
is cleaned at once, with no sheet, and the Cleaned screen leads with Undo (a
banner offers it on other pages while the items are in the Trash). Only a
selection that holds "Check first" (`user_data`) items shows one light sheet
that lists those items with Move to Trash and Cancel; confirming it is what
sets `confirmed_check_first`, with no extra tick and no code. Plan, Approve,
Runs, Doctor and the auto-approve settings are reachable only from one
collapsed "Developer tools" entry at the bottom of Settings, labelled as being
for agents and the command line, and no consumer screen mentions plans,
approval codes or policy. The engine's approval for agents (typed code, exit
75) is unchanged.

## Consequences

* The consumer flow (Smart Scan, Scanning, Results, Cleaned) has no plan,
  hash or code words.
* A compromised webview could call `clean_selected` and move anything a scan
  lists to the trash. It could already do the same through `approve`, since
  the code is shown on screen; the trash, `undo`, the protected list and the
  audit log bound the damage as before.
* Reports and audits can count in-app cleans separately by `gui_confirm`.
* A program that can drive the app's window can press Clean without typing
  anything. This is the same accepted risk as faking a terminal.
