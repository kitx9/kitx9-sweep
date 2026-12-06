#!/usr/bin/env bash
# Build the Linux desktop bundles (deb, rpm, AppImage) in a Debian container, for the container
# host's CPU. Called by scripts/release.sh; runs inside the container, not on your machine.
# Usage (inside the container): release-linux-desktop.sh <source tarball> <out dir>
set -euo pipefail

src_tar="$1"
out="$2"
node_version="24.14.1"
pnpm_version="10.34.8"

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev \
  libssl-dev patchelf file curl xz-utils rpm >/dev/null

case "$(uname -m)" in
  x86_64) node_arch="x64" ;;
  aarch64) node_arch="arm64" ;;
  *) echo "unsupported CPU $(uname -m)" >&2; exit 1 ;;
esac
node_dir="/opt/node-v${node_version}-linux-${node_arch}"
[ -d "$node_dir" ] || curl -fsSL "https://nodejs.org/dist/v${node_version}/node-v${node_version}-linux-${node_arch}.tar.xz" \
  | tar -xJ -C /opt
export PATH="${node_dir}/bin:${PATH}"
npm install -g --force "pnpm@${pnpm_version}" >/dev/null

rm -rf /build && mkdir -p /build && tar -xzf "$src_tar" -C /build
cd /build
pnpm --dir apps/desktop/ui install --frozen-lockfile
cd apps/desktop
APPIMAGE_EXTRACT_AND_RUN=1 NO_STRIP=1 ui/node_modules/.bin/tauri build --bundles deb,rpm,appimage

bundle=/build/apps/desktop/src-tauri/target/release/bundle
mkdir -p "$out"
cp "$bundle"/deb/*.deb "$bundle"/rpm/*.rpm "$bundle"/appimage/*.AppImage "$out"/
ls -l "$out"
