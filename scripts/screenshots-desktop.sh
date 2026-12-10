#!/usr/bin/env bash
# Render the README desktop screenshots from the real Vue UI with fixed demo data.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/screenshots-desktop.sh [--out <dir>]

Builds the Vue UI (apps/desktop/ui), opens it in headless Chromium with the
Tauri IPC answered from fixed demo data, and writes:
  desktop-smart-scan
  desktop-scanning
  desktop-results-map
  desktop-results-list
  desktop-clean-confirm
  desktop-cleaned
  desktop-history
  desktop-settings
  desktop-doctor
(.png and -dark.png) to <dir> (default: .github/assets).

The window is 1280x860 at scale 1.5 (1920x1290 px), in English, with the macOS
layout (data-os=macos) and the sidebar's solid fallback colour, since a headless
page cannot show the window material. The real home is never touched.
Needs: node, pnpm. Downloads Chromium for Playwright on first use.
Not part of `just ci`.
USAGE
}

out=".github/assets"
while [ $# -gt 0 ]; do
  case "$1" in
    --out) out="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done

cd "$(dirname "$0")/.."
for tool in node pnpm; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done

mkdir -p "$out"
out="$(cd "$out" && pwd)"
ui="$PWD/apps/desktop/ui"

work="$(tmp="${TMPDIR:-/tmp}"; mktemp -d "${tmp%/}/kitx9-shots.XXXXXX")"
cleanup() {
  rm -rf "$work"
}
[ -n "${KEEP:-}" ] || trap cleanup EXIT

pnpm --dir "$ui" install --frozen-lockfile
pnpm --dir "$ui" exec playwright install chromium
pnpm --dir "$ui" exec vite build --outDir "$work/dist" --emptyOutDir
(cd "$ui" && node scripts/desktop-shots.mjs --dist "$work/dist" --out "$out")
