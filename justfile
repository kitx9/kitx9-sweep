# Common tasks. Run `just --list` to see them.

targets := "aarch64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu"

default:
    @just --list

build:
    cargo build --workspace

test:
    cargo test --workspace

fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all -- --check

clippy:
    cargo clippy --workspace --all-targets -- -D warnings

# Type-check (and lint) the workspace for every supported OS from this host.
check-all-targets:
    #!/usr/bin/env bash
    set -euo pipefail
    for t in {{targets}}; do
        rustup target add "$t" >/dev/null
        echo "== $t"
        cargo clippy --workspace --all-targets --target "$t" -- -D warnings
    done

reference:
    cargo run -p xtask -- reference

reference-check:
    cargo run -p xtask -- reference --check

# Run a fuzz target on nightly for `secs` seconds (default 60).
fuzz target secs="60":
    cargo +nightly fuzz run {{target}} -- -max_total_time={{secs}}

ci: fmt-check clippy test reference-check check-text check-all-targets

# Build the release binary and install it (see scripts/install.sh -h).
install *args:
    scripts/install.sh {{args}}

# Build the release files into target/dist/<version> (macOS host; see scripts/release.sh -h).
release *args:
    scripts/release.sh {{args}}

# Create a demo home with sample caches and print its path.
demo-home *args:
    scripts/demo-home.sh {{args}}

# Re-render the README screenshots in .github/assets from a demo home.
screenshots:
    scripts/screenshots.sh

# Re-render the README desktop screenshots (needs a Chromium download; not part of `just ci`).
screenshots-desktop:
    scripts/screenshots-desktop.sh

# English-only check: no Vietnamese outside the vi catalogs.
check-text:
    scripts/check-text.sh

# Run the desktop app in development mode.
desktop-dev:
    pnpm --dir apps/desktop/ui install --frozen-lockfile
    cd apps/desktop && ui/node_modules/.bin/tauri dev

# Build a debug bundle of the desktop app.
desktop-build:
    pnpm --dir apps/desktop/ui install --frozen-lockfile
    cd apps/desktop && ui/node_modules/.bin/tauri build --debug

# Check the desktop app (excluded from `just ci` so CLI builds do not need Tauri).
desktop-check:
    pnpm --dir apps/desktop/ui install --frozen-lockfile
    pnpm --dir apps/desktop/ui check:i18n
    pnpm --dir apps/desktop/ui check:icons
    pnpm --dir apps/desktop/ui typecheck
    pnpm --dir apps/desktop/ui test
    cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml
    cargo clippy --manifest-path apps/desktop/src-tauri/Cargo.toml --all-targets -- -D warnings
    cd apps/desktop && ui/node_modules/.bin/tauri build --debug
