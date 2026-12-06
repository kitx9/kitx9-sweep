#!/usr/bin/env bash
# Render the README screenshots from real command output on a demo home.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/screenshots.sh [--out <dir>]

Builds the release binary, creates a demo home (scripts/demo-home.sh),
runs scan, plan, agent apply (exit 75), approve (the code is typed through
expect), apply, runs, undo and doctor against it, and renders each scene to
a PNG in <dir> (default: .github/assets). The demo home is deleted at the
end. Needs: freeze (charmbracelet), expect; on macOS, sips resizes images.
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
for tool in freeze expect; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 1; }
done

cargo build --release -q -p kitx9-sweep-cli
bin="$PWD/target/release/kitx9-sweep"
[ -x "$bin.exe" ] && bin="$bin.exe"
mkdir -p "$out"
out="$(cd "$out" && pwd)"

demo="$(scripts/demo-home.sh)"
work="$(tmp="${TMPDIR:-/tmp}"; mktemp -d "${tmp%/}/kitx9-shots.XXXXXX")"
cleanup() { rm -rf "$demo" "$work"; }
trap cleanup EXIT

export HOME="$demo" XDG_CACHE_HOME="$demo/.cache" XDG_STATE_HOME="$demo/.local/state" \
  XDG_DATA_HOME="$demo/.local/share" XDG_CONFIG_HOME="$demo/.config" KITX9_SWEEP_LANG=en

prompt() { printf '\033[38;5;71m$\033[0m \033[1m%s\033[0m\n' "$1"; }
k=kitx9-sweep

{ prompt "$k scan"; "$bin" scan; } > "$work/scan.txt"
{ prompt "$k plan"; "$bin" plan | grep -v '^Expires'; } > "$work/plan.txt"

plan_file="$(find "$demo" -path '*kitx9-sweep/plans/*.json' | head -1)"
[ -n "$plan_file" ] || { echo "no plan file was written" >&2; exit 1; }
hash="$(basename "$plan_file" .json)"
code="$(printf '%s' "${hash:0:4}" | tr 'a-f' 'A-F')"

{
  prompt "$k agent apply --plan $hash.json"
  set +e; "$bin" agent apply --plan "$plan_file"; rc=$?; set -e
  printf '\033[38;5;245m# exit code %s: waiting for a human\033[0m\n' "$rc"
} > "$work/agent-pending.txt"

cat > "$work/approve.exp" <<EXP
log_user 1
spawn -noecho $bin approve $hash
expect -re "code"
sleep 0.3
send "$code\r"
expect eof
EXP
{ prompt "$k approve $hash"; expect "$work/approve.exp" | tr -d '\r'; } > "$work/approve.txt"

{
  prompt "$k apply --plan $hash.json"; "$bin" apply --plan "$plan_file"; echo
  prompt "$k runs"; "$bin" runs; echo
  run="$("$bin" runs | awk 'NR==1 {print $1}')"
  prompt "$k undo $run"; "$bin" undo "$run"
} > "$work/apply-undo.txt"
{ prompt "$k doctor"; "$bin" doctor; } > "$work/doctor.txt"

for scene in scan plan agent-pending approve apply-undo doctor; do
  # Show the demo home as ~ so the images do not carry a temporary path.
  sed -i.bak "s#$demo#~#g" "$work/$scene.txt"
  freeze -x "cat $work/$scene.txt" --window --theme dracula --background "#1e1f29" \
    --padding 20,28 --margin 0 --border.radius 10 --font.size 14 --line-height 1.3 \
    -o "$out/$scene.png" >/dev/null </dev/null
  if command -v sips >/dev/null; then sips -Z 1800 "$out/$scene.png" >/dev/null; fi
  echo "wrote $out/$scene.png"
done
