# Building

## Toolchain

* Rust stable, edition 2024, MSRV 1.85.
* [`just`](https://just.systems) for the task shortcuts (optional; each target is a plain cargo command).
* Nightly Rust and `cargo-fuzz`, only for fuzzing.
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
