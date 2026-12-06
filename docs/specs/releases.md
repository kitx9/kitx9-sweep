# Releases

Status: planned · Priority: P2

No release builds exist yet. This spec covers building, publishing and announcing them.

## Workflow

`.github/workflows/release.yml`, started by hand only (`workflow_dispatch` with a `version` input), never on
push or tag. It:

1. Checks that `Cargo.toml` has the version and `docs/releases/<version>.md` exists.
2. Runs `just ci`.
3. Builds release binaries: `aarch64-apple-darwin`, `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`,
   `aarch64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu`.
4. Packages `.tar.gz` (macOS, Linux) and `.zip` (Windows) with SHA-256 sums.
5. Creates a draft GitHub release with the notes file as its body. A human publishes it.

## Signing

* macOS: Developer ID signing and notarization, once an account exists. Until then, say in the notes that the
  binary is unsigned.
* Windows: unsigned at first; note the SmartScreen warning.

## Install channels (later)

Homebrew tap, Scoop bucket and winget manifest, each updated by hand from the release assets.
Publishing to crates.io waits for the owner's decision.

## Release notes

`docs/releases/<version>.md`, format in [docs/releases/README.md](../releases/README.md).

## Done when

A dry run of the workflow on a fork produces a draft release with six archives and checksums.
