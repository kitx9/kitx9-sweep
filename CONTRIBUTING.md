# Contributing

## Setup

* Rust stable (edition 2024, MSRV 1.85) and `just`.
* Node.js 24 (`apps/desktop/.nvmrc`), `pnpm`, and Tauri v2 OS prerequisites if working on `apps/desktop/`.
* Optional, to cross-check other OSes from your machine:
  `rustup target add x86_64-pc-windows-msvc x86_64-unknown-linux-gnu aarch64-apple-darwin`.

## Everyday commands

```sh
just build              # build the workspace
just test               # run all tests
just fmt                # format
just clippy             # lint with warnings as errors
just check-all-targets  # clippy for macOS, Windows and Linux targets
just ci                 # fmt check + clippy + test + reference-check + check-text + all targets
just desktop-check      # check the desktop app (outside the Cargo workspace)
```

## Rules for changes

* **English only** in code, comments, docs and commit messages. User-facing
  text goes through message keys in `crates/kitx9-sweep-core/i18n/`; add every
  new key to both `en.toml` and `vi.toml` (mark untranslated values
  `# TODO(vi)`).
* **Three platforms are first-class.** Engine, core and rules are
  OS-agnostic. OS code goes only in `crates/kitx9-sweep-platform/src/{macos,windows,linux,unix}/`,
  one file per port. A change to a port updates all three adapters.
* **Never follow links.** Any code that walks or acts on the file system must
  not follow symlinks, junctions or reparse points.
* **Test use cases with the fakes** in `kitx9_sweep_engine::testing`
  (feature `testing`), not the real disk.
* JSON field names and error codes are a public contract; changing them needs
  a schema version bump.
* Record significant decisions as an ADR in `docs/adr/`.
* Commits: short imperative subject (`engine: add plan selection`), body
  explaining why.

## CI

The CI workflow runs on macOS, Windows and Linux but is started manually
(`workflow_dispatch`). Run `just ci` locally before opening a pull request.
