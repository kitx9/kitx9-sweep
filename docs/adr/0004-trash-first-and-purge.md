# ADR 0004: Trash first, purge later

* Status: accepted
* Date: 2026-12-06

## Context

Permanent deletion cannot be undone. Moving to the trash can, but frees no
space until the trash is emptied, and emptying the user's whole trash would
delete things kitx9-sweep never touched.

## Decision

* `apply` moves items to the OS trash (`~/.Trash`, Recycle Bin, freedesktop
  trash) and records a `TrashTicket` per item in the run.
* `undo <run-id>` restores a run's trashed items.
* `purge` permanently deletes only items named by tickets in kitx9-sweep runs,
  and only after a retention period (default 72 hours). It never empties the
  whole trash.
* `purge --purge-now` skips retention and is for humans only (TTY required);
  agents and policies cannot use it. Policies may purge after retention.
* Reports separate `freed_now` (for example native cleanup commands) from
  `pending_trash` (bytes freed only by a later `purge`).
* Native cleanup commands (`pnpm store prune`, …) bypass the trash, are not
  undoable, and plans mark them as such.

## Consequences

* Mistakes are recoverable for at least the retention period.
* Reported savings are honest: nothing is counted as freed while it sits in
  the trash.
* `emergency` mode, for a full disk, frees a reserve file first so the audit
  log can still be written.
