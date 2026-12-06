#!/bin/sh
# Download a kitx9-sweep release build, check it against SHA256SUMS.txt and install the binary.
set -eu

REPO="kitx9/kitx9-sweep"

usage() {
  cat <<'USAGE'
Usage: get.sh [--version <x.y.z>] [--dir <dir>]

Downloads the command-line build for this machine (macOS, Linux; x86_64 or arm64)
from GitHub Releases, checks its SHA-256 and installs kitx9-sweep into <dir>.

  --version <x.y.z>  release to install (default: the newest, prereleases included)
  --dir <dir>        install directory (default: ~/.local/bin)

  curl -fsSL https://raw.githubusercontent.com/kitx9/kitx9-sweep/main/scripts/get.sh | sh
USAGE
}

version=""
dir="${HOME}/.local/bin"
while [ $# -gt 0 ]; do
  case "$1" in
    --version) version="${2#v}"; shift 2 ;;
    --dir) dir="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done

fail() { echo "get.sh: $*" >&2; exit 1; }
command -v curl >/dev/null || fail "curl not found"
command -v tar >/dev/null || fail "tar not found"

case "$(uname -s)" in
  Darwin) os="apple-darwin" ;;
  Linux) os="unknown-linux-gnu" ;;
  *) fail "unsupported OS $(uname -s); on Windows use scripts/get.ps1" ;;
esac
case "$(uname -m)" in
  x86_64|amd64) arch="x86_64" ;;
  arm64|aarch64) arch="aarch64" ;;
  *) fail "unsupported CPU $(uname -m)" ;;
esac

if [ -z "$version" ]; then
  # /releases/latest skips prereleases, so take the first entry of the full list.
  version=$(curl -fsSL "https://api.github.com/repos/${REPO}/releases?per_page=1" \
    | sed -n 's/.*"tag_name": *"v\{0,1\}\([^"]*\)".*/\1/p' | head -n 1)
  [ -n "$version" ] || fail "could not find a release"
fi

name="kitx9-sweep-${version}-${arch}-${os}"
base="https://github.com/${REPO}/releases/download/v${version}"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

echo "Downloading ${name}.tar.gz"
curl -fsSL -o "${tmp}/${name}.tar.gz" "${base}/${name}.tar.gz" || fail "download failed: ${base}/${name}.tar.gz"
curl -fsSL -o "${tmp}/SHA256SUMS.txt" "${base}/SHA256SUMS.txt" || fail "download failed: SHA256SUMS.txt"

expected=$(awk -v f="${name}.tar.gz" '$2 == f { print $1 }' "${tmp}/SHA256SUMS.txt")
[ -n "$expected" ] || fail "${name}.tar.gz is not listed in SHA256SUMS.txt"
if command -v sha256sum >/dev/null; then
  actual=$(sha256sum "${tmp}/${name}.tar.gz" | awk '{ print $1 }')
else
  actual=$(shasum -a 256 "${tmp}/${name}.tar.gz" | awk '{ print $1 }')
fi
[ "$expected" = "$actual" ] || fail "checksum mismatch for ${name}.tar.gz"

tar -xzf "${tmp}/${name}.tar.gz" -C "$tmp"
mkdir -p "$dir"
cp "${tmp}/${name}/kitx9-sweep" "${dir}/kitx9-sweep"
chmod 755 "${dir}/kitx9-sweep"
if [ "$os" = "apple-darwin" ]; then
  # The build is not notarized yet; curl does not set the quarantine flag, but clear it if present.
  xattr -d com.apple.quarantine "${dir}/kitx9-sweep" 2>/dev/null || true
fi

echo "Installed kitx9-sweep ${version} to ${dir}/kitx9-sweep"
case ":${PATH}:" in
  *":${dir}:"*) ;;
  *) echo "Add ${dir} to your PATH to run it by name." ;;
esac
echo "Next: kitx9-sweep doctor"
