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

## Amendment: file identity and per-entry state (2026-12-06)

Trash names are reused. Once an item kitx9-sweep trashed is gone (the user
emptied the trash, or restored it by hand), the user's own later trash can
land under the same name, and a ticket's `trash_path` then names something
kitx9-sweep never touched. So:

* At trash time the ticket records the identity of what landed at
  `trash_path`, read without following links: device and inode on macOS and
  Linux, volume serial number and file index on Windows, plus size and mtime.
* `undo` and `purge` compare that identity with what is at `trash_path` now.
  On a mismatch they skip the entry with a reason and never restore or
  delete it. They fail closed: a ticket with no recorded identity, or an
  identity that cannot be read now, is never acted on.
* Each trashed entry carries a state in the run: `in_trash`, `restored`,
  `purged`, `gone` or `skipped` (with a reason). `undo` and `purge` save it
  after every entry; restored, purged, gone and skipped entries are not
  touched again. An unreadable identity is retried next time. `runs` reports
  as `pending_trash` only entries still `in_trash`.
* `purge` writes its audit record only after the identity check passes,
  right before the delete; nothing is logged for entries that are gone or
  skipped.
* `apply` saves the run before its first item (as `failed`, until it
  finishes) and after every entry, so a killed apply leaves a run that `undo`
  and `purge` can use. Run ids are `run-<unix ms>-<8 hex digits>`, so two
  applies in the same millisecond never share a run file.
* These fields are in `run@2`. Runs written before (`run@1`) still load, but
  their tickets have no identity, so `undo` and `purge` skip them; restore
  those items from the OS trash by hand. `run@3` only renamed the kebab-case
  enum values to snake_case (`in_trash`); `run@2` files still load.

## Amendment: immediate purge is decided by the engine (2026-12-06)

* Any purge that may delete items sooner than the default retention is an
  immediate purge: `--purge-now`, and also any `retention_hours` below 72 in
  `config.toml`, which is as easy to set as a flag. The engine refuses an
  immediate purge with `purge_needs_tty` unless the caller is a human at an
  interactive terminal (stdin and stdout, as for `approve`; the TUI runs only
  on one). The desktop window and agents are not terminals.
* `config.toml` is read by one loader in `kitx9-sweep-platform`; the CLI, the
  TUI and the desktop app all build their purge request from it, so they
  use the same retention.

## Consequences

* Mistakes are recoverable for at least the retention period.
* `purge` can only delete an object kitx9-sweep itself moved to the trash,
  never one that merely took over its name.
* Reported savings are honest: nothing is counted as freed while it sits in
  the trash.
* `emergency` mode, for a full disk, frees a reserve file first so the audit
  log can still be written.
