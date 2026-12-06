#!/usr/bin/env bash
# Build the release files locally (no GitHub Actions) into target/dist/<version>.
# Runs on macOS: it cross-builds the command line for Linux and Windows, and the desktop app for
# Windows; the Linux desktop app is built in a container for the container host's CPU.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/release.sh [--skip-desktop] [--skip-linux-desktop] [--allow-dirty]

Builds into target/dist/<version>:
  command line   kitx9-sweep-<v>-<target>.tar.gz (.zip on Windows) for
                 aarch64/x86_64-apple-darwin, x86_64/aarch64-unknown-linux-gnu (glibc 2.17),
                 x86_64-pc-windows-gnu
  desktop app    kitx9-sweep-desktop-<v>-macos-universal.dmg
                 kitx9-sweep-desktop-<v>-windows-x64-setup.exe (cross-built, NSIS)
                 kitx9-sweep-desktop-<v>-linux-<arch>.{deb,rpm,AppImage} (in a container)
  SHA256SUMS.txt

Needs: macOS, rustup targets (added automatically), zig and cargo-zigbuild, llvm (clang-cl)
and nsis from Homebrew, cargo-xwin, pnpm, and podman or docker for the Linux desktop app
(set CONTAINER=docker to use docker). Publishing stays a manual step; the script prints the
gh command at the end.

  --skip-desktop         build the command line only
  --skip-linux-desktop   skip the container build of the Linux desktop app
  --allow-dirty          build even when the working tree has changes
USAGE
}

skip_desktop=0
skip_linux_desktop=0
allow_dirty=0
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-desktop) skip_desktop=1; shift ;;
    --skip-linux-desktop) skip_linux_desktop=1; shift ;;
    --allow-dirty) allow_dirty=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done

cd "$(dirname "$0")/.."
root=$(pwd)
fail() { echo "release.sh: $*" >&2; exit 1; }

[ "$(uname -s)" = Darwin ] || fail "run this on macOS (it builds the macOS app and cross-builds the rest)"
if [ "$allow_dirty" -eq 0 ] && [ -n "$(git status --porcelain)" ]; then
  fail "the working tree has changes; commit them or pass --allow-dirty"
fi
for tool in cargo rustup cargo-zigbuild zig; do
  command -v "$tool" >/dev/null || fail "$tool not found (brew install zig; cargo install --locked cargo-zigbuild)"
done

version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || fail "no version in Cargo.toml"
desktop_version=$(sed -n 's/^  "version": "\(.*\)",/\1/p' apps/desktop/src-tauri/tauri.conf.json)
[ "$version" = "$desktop_version" ] || fail "Cargo.toml says $version but tauri.conf.json says $desktop_version"

dist="target/dist/${version}"
rm -rf "$dist"
mkdir -p "$dist"
echo "Building kitx9-sweep ${version} from $(git rev-parse --short HEAD) into ${dist}"

# Command line.
cli_targets=(aarch64-apple-darwin x86_64-apple-darwin x86_64-unknown-linux-gnu aarch64-unknown-linux-gnu x86_64-pc-windows-gnu)
rustup target add "${cli_targets[@]}" >/dev/null
for t in "${cli_targets[@]}"; do
  echo "== command line: $t"
  case "$t" in
    *-apple-darwin) cargo build --release --locked -p kitx9-sweep-cli --target "$t" ;;
    *-linux-gnu) cargo zigbuild --release --locked -p kitx9-sweep-cli --target "${t}.2.17" ;;
    *) cargo zigbuild --release --locked -p kitx9-sweep-cli --target "$t" ;;
  esac
  name="kitx9-sweep-${version}-${t}"
  stage="${dist}/stage/${name}"
  mkdir -p "$stage"
  cp README.md LICENSE "$stage/"
  if [ "$t" = x86_64-pc-windows-gnu ]; then
    cp "target/${t}/release/kitx9-sweep.exe" "$stage/"
    (cd "${dist}/stage" && zip -qr "../${name}.zip" "$name")
  else
    cp "target/${t}/release/kitx9-sweep" "$stage/"
    tar -C "${dist}/stage" -czf "${dist}/${name}.tar.gz" "$name"
  fi
done
rm -rf "${dist}/stage"

if [ "$skip_desktop" -eq 0 ]; then
  command -v pnpm >/dev/null || fail "pnpm not found"
  pnpm --dir apps/desktop/ui install --frozen-lockfile >/dev/null
  tauri="${root}/apps/desktop/ui/node_modules/.bin/tauri"
  bundle="${root}/apps/desktop/src-tauri/target"

  echo "== desktop: macOS universal"
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
  (cd apps/desktop && "$tauri" build --target universal-apple-darwin --bundles dmg)
  cp "${bundle}/universal-apple-darwin/release/bundle/dmg/kitx9-sweep_${version}_universal.dmg" \
    "${dist}/kitx9-sweep-desktop-${version}-macos-universal.dmg"

  echo "== desktop: Windows x64 (cross-built)"
  llvm_bin="$(brew --prefix llvm 2>/dev/null)/bin"
  [ -x "${llvm_bin}/clang-cl" ] || fail "clang-cl not found (brew install llvm)"
  command -v makensis >/dev/null || fail "makensis not found (brew install nsis)"
  command -v cargo-xwin >/dev/null || fail "cargo-xwin not found (cargo install --locked cargo-xwin)"
  rustup target add x86_64-pc-windows-msvc >/dev/null
  (cd apps/desktop && PATH="${llvm_bin}:${PATH}" "$tauri" build --runner cargo-xwin \
    --target x86_64-pc-windows-msvc --bundles nsis)
  cp "${bundle}/x86_64-pc-windows-msvc/release/bundle/nsis/kitx9-sweep_${version}_x64-setup.exe" \
    "${dist}/kitx9-sweep-desktop-${version}-windows-x64-setup.exe"

  if [ "$skip_linux_desktop" -eq 0 ]; then
    engine="${CONTAINER:-podman}"
    command -v "$engine" >/dev/null || fail "$engine not found (or pass --skip-linux-desktop)"
    # Native CPU only: emulated builds crash (qemu), so ask for the host's platform explicitly.
    case "$(uname -m)" in
      arm64) linux_arch=arm64; platform=linux/arm64 ;;
      *) linux_arch=x64; platform=linux/amd64 ;;
    esac
    echo "== desktop: Linux ${linux_arch} (container)"
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    git archive --format=tar.gz -o "${work}/src.tar.gz" HEAD
    container=$("$engine" create --platform "$platform" docker.io/library/rust:1-bookworm \
      bash /release-linux-desktop.sh /src.tar.gz /out)
    "$engine" cp "${work}/src.tar.gz" "${container}:/src.tar.gz"
    "$engine" cp scripts/release-linux-desktop.sh "${container}:/release-linux-desktop.sh"
    if ! "$engine" start -a "$container"; then
      "$engine" rm -f "$container" >/dev/null
      fail "the Linux desktop build failed"
    fi
    mkdir -p "${work}/out"
    "$engine" cp "${container}:/out/." "${work}/out/"
    "$engine" rm -f "$container" >/dev/null
    for f in "${work}"/out/*; do
      ext="${f##*.}"
      cp "$f" "${dist}/kitx9-sweep-desktop-${version}-linux-${linux_arch}.${ext}"
    done
  fi
fi

(cd "$dist" && shasum -a 256 -- * > SHA256SUMS.txt)
echo
ls -l "$dist"
echo
echo "Publish (after testing) with:"
echo "  gh release create v${version} --target $(git rev-parse HEAD) --prerelease --title \"kitx9-sweep ${version}\" --notes-file <notes.md> ${dist}/*"
