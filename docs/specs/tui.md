# TUI

Status: in progress (Scan, Plan, Approve and Runs screens done) · Priority: P2

`kitx9-sweep tui`: a full-screen terminal interface built into the binary with `ratatui`, behind the `tui`
feature (on by default). It works over SSH and on all three OSes.

## Screens

1. **Scan**: items grouped by tool, with risk, size and a checkbox. Space toggles, `/` filters, `e` explains
   the selected item.
2. **Plan**: the selected items, totals, items that are not undoable marked clearly. Shows the plan hash.
3. **Approve**: the code typed by hand, as in TTY approval. Records the approval with `by: tui`.
4. **Runs**: past runs, with undo for a run and purge for old trash.

Plans that an agent created appear on the Plan screen too, since the state directory is shared.

## Rules

* The TUI calls engine use cases; it holds no cleaning logic.
* `user_data` items are never selected by default; `protected` items never appear.
* All text through the message catalogs (en and vi).
* Works at 80x24; colors degrade to plain text when `NO_COLOR` is set.

## Done when

Snapshot tests render each screen with `ratatui`'s test backend and the in-memory fakes, and the README
screenshot set includes the TUI.
