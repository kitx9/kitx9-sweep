#!/usr/bin/env bash
# Create a demo home directory with sample caches.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/demo-home.sh [<dir>] [--small] [--env]

Creates <dir> (default: a new temporary directory) laid out like a home
directory with sample developer caches, and prints its path (or export
lines for a safe environment with --env). Files are filled with zeros so
they take real disk space: about 1 GB, or about 20 MB with --small. The
directory must not exist yet.

Use it with:
  HOME=<dir> XDG_CACHE_HOME=<dir>/.cache XDG_STATE_HOME=<dir>/.local/state \
    XDG_DATA_HOME=<dir>/.local/share XDG_CONFIG_HOME=<dir>/.config \
    KITX9_SWEEP_CONFIG=<dir>/.config/kitx9-sweep/config.toml kitx9-sweep scan
Or:
  eval "$(scripts/demo-home.sh --small --env)"
USAGE
}

dir=""
scale=1
env_out=0
while [ $# -gt 0 ]; do
  case "$1" in
    --small) scale=50; shift ;;
    --env) env_out=1; shift ;;
    -h|--help) usage; exit 0 ;;
    -*) usage >&2; exit 2 ;;
    *) dir="$1"; shift ;;
  esac
done

if [ -z "$dir" ]; then
  dir="$(tmp="${TMPDIR:-/tmp}"; mktemp -d "${tmp%/}/kitx9-demo.XXXXXX")"
elif [ -e "$dir" ]; then
  echo "refusing to use an existing path: $dir" >&2
  exit 1
else
  mkdir -p "$dir"
fi

# mk <path> <MiB>: a file of real (non-sparse) zeros.
mk() {
  local path="$dir/$1" mib=$(( ($2 + scale - 1) / scale ))
  mkdir -p "$(dirname "$path")"
  dd if=/dev/zero of="$path" bs=1048576 count="$mib" 2>/dev/null
}

case "$(uname -s)" in
  Darwin)
    mk "Library/Developer/Xcode/DerivedData/Atlas-abcd/Build/Intermediates.noindex/obj.bin" 380
    mk "Library/Developer/Xcode/DerivedData/Atlas-abcd/Index.noindex/index.db" 40
    mk "Library/Developer/Xcode/Archives/2026-11-20/Atlas.xcarchive/Products/app.bin" 150
    mk "Library/Caches/pip/http-v2/a/b/wheel" 60
    old_log="Library/Logs/DiagnosticReports/Atlas-2026-10-01.ips"
    ;;
  *)
    mk ".cache/pip/http-v2/a/b/wheel" 60
    mk ".cache/go-build/00/obj" 200
    old_log=".cache/old-crash/Atlas-2026-10-01.log"
    ;;
esac
mk ".npm/_cacache/content-v2/sha512/aa/pkg.tgz" 180
mk ".cargo/registry/cache/index.crates.io-1949cf8c6b5b557f/serde-1.0.228.crate" 120
mk ".cargo/registry/src/index.crates.io-1949cf8c6b5b557f/serde-1.0.228/src.rs" 60
mk "$old_log" 2
touch -t 202609010000 "$dir/$old_log"
mkdir -p "$dir/Desktop" "$dir/Documents"

if [ "$env_out" -eq 1 ]; then
  printf 'export HOME=%q XDG_CACHE_HOME=%q XDG_STATE_HOME=%q XDG_DATA_HOME=%q XDG_CONFIG_HOME=%q KITX9_SWEEP_CONFIG=%q\n' \
    "$dir" "$dir/.cache" "$dir/.local/state" "$dir/.local/share" "$dir/.config" "$dir/.config/kitx9-sweep/config.toml"
else
  echo "$dir"
fi
