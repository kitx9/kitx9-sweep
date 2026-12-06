#!/usr/bin/env bash
# Render the README desktop screenshots from real engine output on a demo home.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/screenshots-desktop.sh [--out <dir>]

Builds the release CLI, creates a demo home (scripts/demo-home.sh --env) and
records the CLI's JSON for scan, plan, a pending approval, an applied run, the
run's detail and undo. It then builds the Vue UI (apps/desktop/ui), opens it in
headless Chromium with the Tauri IPC answered from that JSON, and writes
desktop-{scan,plan,approve,runs}.png and their -dark twins to <dir> (default:
.github/assets). The window is 1600x1000 at scale 1.125 (1800 px wide), in
English. The real home is never touched; the demo home is deleted at the end,
and its path is shown as ~. Needs: node, pnpm, expect. Downloads Chromium for
Playwright on first use. Not part of `just ci`.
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
for tool in node pnpm expect; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done

cargo build --release -q -p kitx9-sweep-cli
bin="$PWD/target/release/kitx9-sweep"
[ -x "$bin.exe" ] && bin="$bin.exe"
mkdir -p "$out"
out="$(cd "$out" && pwd)"
ui="$PWD/apps/desktop/ui"

work="$(tmp="${TMPDIR:-/tmp}"; mktemp -d "${tmp%/}/kitx9-shots.XXXXXX")"
demo=""
holder=""
cleanup() {
  [ -z "$holder" ] || kill "$holder" 2>/dev/null || true
  rm -rf "$work"
  [ -z "$demo" ] || rm -rf "$demo"
}
[ -n "${KEEP:-}" ] || trap cleanup EXIT

# The demo home is only ever entered inside this subshell, so Playwright and
# pnpm keep the real HOME for their own caches.
demo_env="$(scripts/demo-home.sh --env)"
demo="$(eval "$demo_env"; printf '%s' "$HOME")"
cli() { ( eval "$demo_env"; export KITX9_SWEEP_LANG=en; exec "$bin" "$@" ); }
data="$work/data"
mkdir -p "$data"

# One cache is held open by a running process, so the engine reports it as in
# use and the scan shows a locked, non-plannable item.
held="$(find "$demo/Library/Developer/Xcode/DerivedData" "$demo/.cache/go-build" -type f 2>/dev/null | head -1 || true)"
[ -n "$held" ] || { echo "no demo file to hold open" >&2; exit 1; }
( exec 3<"$held"; exec sleep 600 ) &
holder=$!
sleep 1
cli --json scan > "$data/scan.json"
kill "$holder"; wait "$holder" 2>/dev/null || true; holder=""

cli --json plan > "$data/plan.json"
hash="$(node -e 'process.stdout.write(JSON.parse(require("fs").readFileSync(process.argv[1])).plan_hash)' "$data/plan.json")"
code="$(printf '%s' "${hash:0:4}" | tr 'a-f' 'A-F')"
plan_file="$(find "$demo" -path "*kitx9-sweep/plans/$hash.json" | head -1)"
[ -n "$plan_file" ] || { echo "no plan file was written" >&2; exit 1; }

# An agent cannot approve: the engine answers with the pending document (exit 75).
set +e; cli agent apply --plan "$plan_file" > "$data/pending.json"; rc=$?; set -e
[ "$rc" -eq 75 ] || { echo "expected exit 75 from agent apply, got $rc" >&2; exit 1; }

# A human approves with the code, typed into a terminal through expect.
cat > "$work/approve.exp" <<EXP
log_user 0
spawn -noecho env HOME=$demo XDG_CACHE_HOME=$demo/.cache XDG_STATE_HOME=$demo/.local/state XDG_DATA_HOME=$demo/.local/share XDG_CONFIG_HOME=$demo/.config KITX9_SWEEP_CONFIG=$demo/.config/kitx9-sweep/config.toml KITX9_SWEEP_LANG=en $bin approve $hash
expect -re "code"
sleep 0.3
send "$code\r"
expect eof
EXP
expect "$work/approve.exp" >/dev/null

cli --json apply --plan "$plan_file" > "$data/apply.json"
cli --json runs > "$data/runs.json"
run="$(node -e 'process.stdout.write(JSON.parse(require("fs").readFileSync(process.argv[1])).runs[0].id)' "$data/runs.json")"
cli --json runs show "$run" > "$data/run.json"
cli --json undo "$run" > "$data/undo.json"

# Show the demo home as ~ so the images carry no temporary path. The resolved
# form (macOS /private prefix) goes first.
for f in "$data"/*.json; do
  sed -i.bak -e "s#/private$demo#~#g" -e "s#$demo#~#g" "$f"
  rm -f "$f.bak"
done
if grep -rlF "${demo##*/}" "$data"; then echo "a temporary path is left in the data" >&2; exit 1; fi

pnpm --dir "$ui" install --frozen-lockfile
pnpm --dir "$ui" exec playwright install chromium
pnpm --dir "$ui" exec vite build --outDir "$work/dist" --emptyOutDir
(cd "$ui" && node scripts/desktop-shots.mjs --dist "$work/dist" --data "$data" --out "$out")
