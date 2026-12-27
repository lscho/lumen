#!/usr/bin/env bash
# Build a macOS .app, ICNS icon, ZIP and DMG from a release binary.
set -euo pipefail

target="${1:?Usage: package_macos.sh <target-triple>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | head -1)"

case "$target" in
  aarch64-apple-darwin) arch="arm64" ;;
  x86_64-apple-darwin) arch="x64" ;;
  *) echo "Unsupported macOS target: $target" >&2; exit 2 ;;
esac

[[ "$(uname -s)" == "Darwin" ]] || { echo "This script must run on macOS" >&2; exit 2; }
command -v sips >/dev/null || { echo "sips is required" >&2; exit 2; }
command -v iconutil >/dev/null || { echo "iconutil is required" >&2; exit 2; }

binary="$root/target/$target/release/ai-image-workbench"
bundle_root="$root/target/$target/release/bundle"
app="$bundle_root/macos/Lumen.app"
resources="$app/Contents/Resources"
iconset="$bundle_root/Lumen.iconset"
zip="$bundle_root/Lumen-$version-macos-$arch.zip"
dmg="$bundle_root/Lumen-$version-macos-$arch.dmg"

[[ -x "$binary" ]] || { echo "Missing release binary: $binary" >&2; exit 1; }
rm -rf "$app" "$iconset" "$zip" "$dmg"
mkdir -p "$app/Contents/MacOS" "$resources" "$iconset" "$bundle_root/dmg"

copy_icon_size() {
  local logical_size="$1"
  local pixel_size="$2"
  local suffix="$3"
  sips --resampleHeightWidth "$pixel_size" "$pixel_size" \
    "$root/assets/lumen-logo.png" --out "$iconset/icon_${logical_size}${suffix}.png" >/dev/null
}

copy_icon_size 16x16 16 ""
copy_icon_size 16x16 32 "@2x"
copy_icon_size 32x32 32 ""
copy_icon_size 32x32 64 "@2x"
copy_icon_size 128x128 128 ""
copy_icon_size 128x128 256 "@2x"
copy_icon_size 256x256 256 ""
copy_icon_size 256x256 512 "@2x"
copy_icon_size 512x512 512 ""
copy_icon_size 512x512 1024 "@2x"
if ! iconutil --convert icns --output "$resources/Lumen.icns" "$iconset"; then
  echo "iconutil could not compile the iconset, using the PNG-backed fallback" >&2
  python3 "$root/scripts/png_to_icns.py" "$iconset" "$resources/Lumen.icns"
fi

cp "$binary" "$app/Contents/MacOS/Lumen"
chmod 755 "$app/Contents/MacOS/Lumen"
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>Lumen</string>
<key>CFBundleDisplayName</key><string>Lumen · AI 生图工作台</string>
<key>CFBundleIdentifier</key><string>ai.lumen.workbench</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleExecutable</key><string>Lumen</string>
<key>CFBundleIconFile</key><string>Lumen.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleDevelopmentRegion</key><string>en</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST

cp "$root/assets/lumen-logo.png" "$resources/lumen-logo.png"
printf 'Lumen %s\n' "$version" > "$resources/README.txt"

sign_identity="${SIGN_IDENTITY:--}"
codesign --force --deep --sign "$sign_identity" "$app"
codesign --verify --deep --strict "$app"
ditto --keepParent --norsrc -c -k "$app" "$zip"
if ! hdiutil create -volname "Lumen" -srcfolder "$app" -ov -format UDZO "$dmg" >/dev/null; then
  echo "hdiutil could not create a DMG on this host; the ZIP and .app remain available" >&2
fi

echo "Created $app"
echo "Created $zip"
[[ -f "$dmg" ]] && echo "Created $dmg"
