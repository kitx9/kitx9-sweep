# Scan and plan fixes

Status: planned · Priority: P0

Four defects found while running 0.0.1 against a demo home directory.

## 1. Nested paths are counted twice

**Seen:** the app-cache rule (`{cache}/*`) matches `Library/Caches/Google`, and the Chrome rule matches a
directory inside it. Both items appear in `scan`, and both are counted in the totals.

**Fix:** after matching, resolve overlaps in `crates/kitx9-sweep-engine/src/usecases/scan.rs`:

* When one item's path is an ancestor of another's, keep the more specific rule's item (the descendant) and
  shrink the ancestor's `bytes_logical` and `bytes_reclaimable` by the descendant's bytes. If the ancestor
  becomes empty, drop it.
* Compare paths component by component, not as strings (`/a/bc` is not inside `/a/b`). On Windows and default
  macOS volumes, compare case-insensitively.
* A plan never holds both an ancestor and its descendant.

**Done when:** a test with the in-memory fakes builds the Google/Chrome layout and asserts that each byte is
counted once in the scan totals and once in the plan.

## 2. Reclaimable is larger than "on disk"

**Seen:** `approve` printed "853.3 MiB reclaimable (840.0 MiB on disk)".

**Fix:** find which figure each word labels. `bytes_reclaimable` must never exceed the allocated size of the
same items. Either the label is wrong (logical size shown as "on disk") or the sum is wrong (item 1 above).
Fix the cause, and add an invariant check: `bytes_reclaimable <= bytes_logical` for every item and for the
totals, enforced in a debug assertion and a unit test.

## 3. `plan` output is hard to read

**Seen:** `Expires` prints raw unix milliseconds, and "Approve with:" is followed by nothing where the plan
file path should be.

**Fix:** in human output, print the expiry as local date and time plus a relative form
(`2026-12-07 09:12 (in 23 h)`), and print the full path of the saved plan file and the exact `approve`
command to run. JSON output keeps the milliseconds field unchanged.

## 4. `agent status` is missing

See [Agent status](agent-status.md).

## Out of scope

Changes to rules, risk levels or the protected list.
