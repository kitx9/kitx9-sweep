# Testing

```sh
just test               # all unit and integration tests
just clippy             # warnings are errors
just reference-check    # docs/reference matches the code
just check-text         # English-only check (no Vietnamese outside vi catalogs)
just desktop-check      # desktop UI typecheck + vitest, Tauri cargo test + clippy, debug bundle
just fuzz <target> 60   # one fuzz target for 60 seconds (nightly)
just ci                 # fmt check, clippy, tests, reference check, check-text, all targets
```

* Use cases are tested with the in-memory fakes in `kitx9_sweep_engine::testing` (feature `testing`). Tests
  never touch real caches, the real trash or the real state directory.
* Platform adapters are tested against temporary directories.
* A golden test pins the plan hash of a sample plan. If it changes, the canonical form or a plan field changed:
  bump the schema version ([ADR 0003](../adr/0003-approval-model.md)).
* Each OS is first-class. Run `just check-all-targets` before a pull request; the CI workflow runs the tests on
  macOS, Windows and Linux when started by hand.
