#!/usr/bin/env bash
# Build Lumen.app, ICNS icon, update-ready ZIP and DMG from a release binary.
# Supports ad-hoc signing (default `-`) or Apple Developer ID signing (`SIGN_IDENTITY`) plus optional
# notarization when APPLE_API_KEY/APPLE_API_ISSUER/APPLE_API_KEY_P8 (or APPLE_ID/APPLE_PASSWORD/APPLE_TEAM_ID) are set.
set -euo pipefail

target="${1:?Usage: package_macos.sh <target-triple>}"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | tr -d '\r' | head -1)"

case "$target" in
  aarch64-apple-darwin) arch="arm64"; expected_arch="arm64" ;;
  x86_64-apple-darwin) arch="x64"; expected_arch="x86_64" ;;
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

# Verify binary architecture and minimum macOS deployment target (13.0).
archs="$(lipo -archs "$binary")"
[[ " $archs " == *" $expected_arch "* ]] || { echo "Binary archs '$archs' do not contain expected $expected_arch" >&2; exit 1; }
if command -v vtool >/dev/null; then
  minos="$(vtool -show-build "$binary" 2>/dev/null | awk '/minos/ {print $2; exit}')"
  if [[ -n "$minos" ]]; then
    awk -v have="$minos" -v max="13.0" 'BEGIN {
      split(have, h, "."); split(max, m, ".");
      if (h[1] > m[1] || (h[1] == m[1] && h[2] > m[2])) {
        printf "Binary requires macOS %s, above 13.0 (set MACOSX_DEPLOYMENT_TARGET=13.0 during cargo build)\n", have > "/dev/stderr";
        exit 1;
      }
    }' || exit 1
    echo "Binary minimum macOS version: $minos"
  fi
fi

workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

rm -rf "$app" "$iconset" "$zip" "$dmg"
mkdir -p "$app/Contents/MacOS" "$resources" "$iconset"

# Full-bleed opaque icon canvas prevents macOS from drawing a light squircle backing ring.
icon_source="$workdir/icon-macos-fullbleed.png"
python3 "$root/scripts/make_macos_icon.py" "$root/assets/lumen-logo.png" "$icon_source"

copy_icon_size() {
  local logical_size="$1"
  local pixel_size="$2"
  local suffix="$3"
  sips --resampleHeightWidth "$pixel_size" "$pixel_size" \
    "$icon_source" --out "$iconset/icon_${logical_size}${suffix}.png" >/dev/null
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
update_public_key="${UPDATE_PUBLIC_KEY:-$(cat "$root/release/updates.pub" 2>/dev/null || true)}"
update_public_key="$(printf '%s' "$update_public_key" | tr -d '[:space:]')"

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
<key>CFBundleDevelopmentRegion</key><string>zh_CN</string>
<key>LSMinimumSystemVersion</key><string>13.0</string>
<key>NSHighResolutionCapable</key><true/>
<key>LumenUpdatePublicKey</key><string>$update_public_key</string>
</dict></plist>
PLIST

cp "$root/assets/lumen-logo.png" "$resources/lumen-logo.png"
[[ -f "$root/LICENSE" ]] && cp "$root/LICENSE" "$resources/LICENSE"
printf 'Lumen %s\n' "$version" > "$resources/README.txt"
plutil -lint "$app/Contents/Info.plist" >/dev/null
touch "$app"

sign_identity="${SIGN_IDENTITY:--}"

sign_args=(--force --deep --sign "$sign_identity")
if [[ "$sign_identity" != "-" ]]; then
  sign_args=(--force --options runtime --timestamp --sign "$sign_identity")
fi
codesign "${sign_args[@]}" "$app"
codesign --verify --deep --strict "$app"

notarize_artifact() {
  local file="$1"
  local label="$2"
  echo "Submitting $label for notarization..."
  if [[ -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_ISSUER:-}" && -n "${APPLE_API_KEY_P8:-}" ]]; then
    local key_path="$workdir/AuthKey_${APPLE_API_KEY}.p8"
    if printf '%s' "$APPLE_API_KEY_P8" | grep -q "BEGIN PRIVATE KEY"; then
      printf '%s\n' "$APPLE_API_KEY_P8" > "$key_path"
    else
      printf '%s' "$APPLE_API_KEY_P8" | base64 --decode > "$key_path" 2>/dev/null \
        || printf '%s' "$APPLE_API_KEY_P8" | base64 -D > "$key_path"
    fi
    chmod 600 "$key_path"
    grep -q "PRIVATE KEY" "$key_path" || { echo "APPLE_API_KEY_P8 解码后不是有效的 .p8 私钥" >&2; return 1; }
    xcrun notarytool submit "$file" --key "$key_path" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER" --wait
  elif [[ -n "${APPLE_ID:-}" && -n "${APPLE_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
    xcrun notarytool submit "$file" --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID" --wait
  else
    return 1
  fi
}

notary_enabled=0
if [[ "$sign_identity" != "-" ]] && {
  [[ -n "${APPLE_API_KEY:-}" && -n "${APPLE_API_ISSUER:-}" && -n "${APPLE_API_KEY_P8:-}" ]] ||
  [[ -n "${APPLE_ID:-}" && -n "${APPLE_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]
}; then
  notary_enabled=1
fi

if [[ "${REQUIRE_NOTARIZATION:-0}" == "1" && "$notary_enabled" != "1" ]]; then
  echo "正式 Release 要求 Apple 公证，但公证凭据不完整（notarized=0）。请检查 APPLE_API_KEY / APPLE_API_ISSUER / APPLE_API_KEY_P8。" >&2
  exit 1
fi

# Notarize and staple the .app first so both DMG and ZIP ship the stapled ticket.
if [[ "$notary_enabled" == "1" ]]; then
  notary_app_zip="$workdir/Lumen-notary.zip"
  ditto --keepParent -c -k "$app" "$notary_app_zip"
  notarize_artifact "$notary_app_zip" "Lumen.app"
  xcrun stapler staple "$app"
  codesign --verify --deep --strict "$app"
  spctl --assess --type execute --verbose "$app"
fi

# Build DMG once (Lumen.app + Applications symlink + window layout), then sign/notarize it.
bash "$root/scripts/create_macos_dmg.sh" "$app" "$dmg"
if [[ "$sign_identity" != "-" ]]; then
  codesign --force --options runtime --timestamp --sign "$sign_identity" "$dmg"
  codesign --verify "$dmg"
fi
if [[ "$notary_enabled" == "1" ]]; then
  notarize_artifact "$dmg" "DMG"
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
fi

# Update-ready ZIP created AFTER notarization/stapling so updates carry the stapled ticket too.
ditto --keepParent --norsrc -c -k "$app" "$zip"

echo "Created $app (sign identity: $sign_identity, notarized: $notary_enabled)"
echo "Created $zip"
[[ -f "$dmg" ]] && echo "Created $dmg"
