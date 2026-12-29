#!/usr/bin/env bash
# Package Lumen Linux release binary into AppImage (in-app updatable) and .deb (package-managed).
# The binary should be built inside scripts/linux/baseline.sh (glibc <= 2.28).
set -euo pipefail

target="${1:-x86_64-unknown-linux-gnu}"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | tr -d '\r' | head -1)"

case "$target" in
  x86_64-unknown-linux-gnu) machine="x86_64"; deb_arch="amd64" ;;
  aarch64-unknown-linux-gnu) machine="aarch64"; deb_arch="arm64" ;;
  *) echo "Unsupported Linux target: $target" >&2; exit 2 ;;
esac

binary="$root/target/$target/release/ai-image-workbench"
bundle="$root/target/$target/release/bundle"
tools="$root/target/release-tools"
deb_version="${version//-/~}"

[[ -x "$binary" ]] || { echo "Missing release binary: $binary" >&2; exit 1; }
bash "$root/scripts/linux/verify-baseline.sh" "$binary"

appimage_out="$bundle/Lumen-$version-linux-$machine.AppImage"
deb_out="$bundle/Lumen-$version-linux-$deb_arch.deb"
rm -f "$appimage_out" "$deb_out"
mkdir -p "$bundle"

workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

appdir="$workdir/lumen.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
install -m755 "$binary" "$appdir/usr/bin/lumen"
# linuxdeploy validates that icon pixel dimensions match the hicolor directory size (1024 logo must be resized).
convert "$root/assets/lumen-logo.png" -resize 256x256 "$appdir/usr/share/icons/hicolor/256x256/apps/lumen.png"
install -m644 "$appdir/usr/share/icons/hicolor/256x256/apps/lumen.png" "$appdir/lumen.png"
install -m644 "$root/scripts/linux/lumen.desktop" "$appdir/usr/share/applications/lumen.desktop"
if command -v desktop-file-validate >/dev/null; then
  desktop-file-validate "$appdir/usr/share/applications/lumen.desktop"
fi

# Build the .deb using the clean AppDir (independent of AppImage RPATH changes).
deb="$workdir/deb"
mkdir -p "$deb/DEBIAN" "$deb/usr/share/doc/lumen"
cp -a "$appdir/usr" "$deb/"
[[ -f "$root/LICENSE" ]] && install -m644 "$root/LICENSE" "$deb/usr/share/doc/lumen/LICENSE"
cat > "$deb/DEBIAN/control" <<EOF
Package: lumen
Version: $deb_version
Section: graphics
Priority: optional
Architecture: $deb_arch
Maintainer: Lumen <lscho@users.noreply.github.com>
Homepage: https://github.com/lscho/lumen
Depends: libc6 (>= 2.28), libgcc-s1, fontconfig, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libwayland-client0
Recommends: fonts-noto-cjk, zenity
Description: Local-first AI image generation workbench
 Lumen is a native Rust desktop workbench for OpenAI-compatible and Gemini image
 generation, with an infinite canvas, prompt library and local SQLite storage.
EOF
dpkg-deb --root-owner-group --build "$deb" "$deb_out"
echo "Created $deb_out"

# Build AppImage with pinned, SHA-256-verified linuxdeploy + appimagetool + type2 runtime.
arch_label="x64"
if [[ "$machine" == "aarch64" ]]; then arch_label="arm64"; fi
GITHUB_TOKEN="${GITHUB_TOKEN:-}" node "$root/scripts/linux/download-tools.mjs" "$arch_label"
APPIMAGE_EXTRACT_AND_RUN=1 "$tools/linuxdeploy.AppImage" --appimage-extract-and-run \
  --appdir "$appdir" --executable "$appdir/usr/bin/lumen" \
  --desktop-file "$appdir/usr/share/applications/lumen.desktop" \
  --icon-file "$appdir/usr/share/icons/hicolor/256x256/apps/lumen.png" \
  --exclude-library 'libwayland-*'
install -m755 "$root/scripts/linux/AppRun" "$appdir/AppRun"
ARCH="$machine" APPIMAGE_EXTRACT_AND_RUN=1 "$tools/appimagetool.AppImage" --appimage-extract-and-run \
  --runtime-file "$tools/runtime" "$appdir" "$appimage_out"
chmod 755 "$appimage_out"
echo "Created $appimage_out"
