#!/usr/bin/env bash
# Build kitx9-sweep in release mode and install the binary.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/install.sh [--root <dir>] [--no-tui]

Builds the release binary with cargo and installs it to <dir>/bin
(default: cargo's install root, usually ~/.cargo/bin).

  --root <dir>   install under <dir>/bin
  --no-tui       build without the terminal UI feature
USAGE
}

root=()
features=()
while [ $# -gt 0 ]; do
  case "$1" in
    --root) root=(--root "$2"); shift 2 ;;
    --no-tui) features=(--no-default-features); shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done

cd "$(dirname "$0")/.."
command -v cargo >/dev/null || { echo "cargo not found: install Rust from https://rustup.rs" >&2; exit 1; }
cargo install --locked --path crates/kitx9-sweep-cli "${root[@]}" "${features[@]}"
echo "Installed. Run: kitx9-sweep doctor"
