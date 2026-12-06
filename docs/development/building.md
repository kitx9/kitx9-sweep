# Building

## Toolchain

* Rust stable, edition 2024, MSRV 1.88.
* [`just`](https://just.systems) for the task shortcuts (optional; each target is a plain cargo command).
* Nightly Rust and `cargo-fuzz`, only for fuzzing.
* Node.js 24 (see `apps/desktop/.nvmrc`), `pnpm`, and Tauri v2 OS prerequisites, only for the desktop app (`apps/desktop/`).
* To check other OSes from one machine:
  `rustup target add aarch64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu`.

No C toolchain is needed: blake3 builds with its `pure` feature.

## Commands

| Command | Does |
|---|---|
| `just build` | `cargo build --workspace` |
| `cargo build --release -p kitx9-sweep-cli` | the release binary at `target/release/kitx9-sweep` |
| `just check-all-targets` | clippy for the macOS, Windows and Linux targets |
| `just reference` | regenerate `docs/reference/` |
| `just ci` | everything CI runs |
| `just desktop-dev` | run the desktop app in development mode |
| `just desktop-build` | build a debug bundle of the desktop app |
| `just desktop-check` | check the desktop UI, Tauri Rust crate and debug bundle |
| `pnpm --dir apps/desktop/ui gen:types` | regenerate `apps/desktop/ui/src/api/types.gen.ts` from `docs/reference/schemas/` |
