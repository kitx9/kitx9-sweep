# Audit hash chain

Status: planned · Priority: P2

`audit.jsonl` is append-only by convention. A chain makes any edit or deleted line detectable.

## Design

* Each record gains `prev` (the blake3 hash of the previous line's bytes, without the newline) and `seq`
  (starting at 1). The first record has `prev` equal to 64 zeros.
* A new schema version: `kitx9-sweep/audit@2`. Readers accept `@1` lines before the first `@2` line.
* `kitx9-sweep audit verify` walks the file and reports the first broken link, with exit code 1 when broken.
* `doctor` runs the verification and shows the result.

## Limits

The chain detects tampering; it does not prevent it. Someone who can rewrite the whole file can rebuild the
chain. Say so in `docs/threat-model.md`.

## Done when

Tests cover an intact chain, an edited line, a deleted line and a truncated file. The ADR records the format.
