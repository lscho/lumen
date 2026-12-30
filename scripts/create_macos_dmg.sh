#!/usr/bin/env bash
# Create a compressed read-only DMG containing Lumen.app, an /Applications shortcut and a
# Finder window layout (.DS_Store) so users can drag Lumen onto Applications.
# Usage: create_macos_dmg.sh <Lumen.app path> <output.dmg>
set -euo pipefail

app="${1:?Usage: create_macos_dmg.sh <Lumen.app> <output.dmg>}"
dmg_out="${2:?Usage: create_macos_dmg.sh <Lumen.app> <output.dmg>}"
[[ -d "$app" ]] || { echo "App bundle not found: $app" >&2; exit 1; }

root="$(cd "$(dirname "$0")/.." && pwd)"
workdir="$(mktemp -d -t lumen-dmg)"
stage="$workdir/stage"
rw_dmg="$workdir/Lumen-rw.dmg"
verify_mount="$workdir/verify-mount"
rw_dev=""
verify_dev=""

cleanup() {
  [[ -n "$rw_dev" ]] && hdiutil detach "$rw_dev" -quiet 2>/dev/null || true
  [[ -n "$verify_dev" ]] && hdiutil detach "$verify_dev" -quiet 2>/dev/null || true
  rm -rf "$workdir"
}
trap cleanup EXIT

mkdir -p "$stage/.background" "$verify_mount"

# 1. Stage app + /Applications symlink + Retina background artwork.
ditto "$app" "$stage/Lumen.app"
ln -s /Applications "$stage/Applications"

if command -v swift >/dev/null; then
  if swift "$root/scripts/make_dmg_background.swift" "$stage/.background/background.png" >/dev/null; then
    sips -s dpiWidth 144 -s dpiHeight 144 "$stage/.background/background.png" >/dev/null 2>&1 || true
  else
    echo "Warning: could not render DMG background, continuing without custom background" >&2
    rm -f "$stage/.background/background.png"
  fi
fi

# 2. Create a read/write HFS+ image so Finder can persist .DS_Store.
rm -f "$dmg_out" "$rw_dmg"
hdiutil create -volname "Lumen" -srcfolder "$stage" -ov -format UDRW -fs HFS+ "$rw_dmg" >/dev/null 2>&1
hdiutil attach "$rw_dmg" -readwrite -noverify -noautoopen -plist > "$workdir/attach.plist" 2>/dev/null

# Parse mount-point and device node from plist without shell word-splitting (paths may contain spaces).
read_plist_field() {
  python3 - "$1" "$2" <<'PY'
import plistlib, sys
p = plistlib.load(open(sys.argv[1], "rb"))
for e in p.get("system-entities", []):
    if e.get("mount-point") and e.get("dev-entry", "").startswith("/dev/disk"):
        print(e[sys.argv[2]])
        break
PY
}
mount_dir="$(read_plist_field "$workdir/attach.plist" mount-point)"
rw_dev="$(read_plist_field "$workdir/attach.plist" dev-entry)"
[[ -n "$mount_dir" && -n "$rw_dev" ]] || { echo "Failed to determine DMG mount point" >&2; exit 1; }
[[ -d "$mount_dir/.fseventsd" ]] && touch "$mount_dir/.fseventsd/no_log" 2>/dev/null || true

# 3. Write Finder window layout (.DS_Store): icon view, size, positions, optional background.
#    Positions are set before the optional background so core layout always persists even if
#    background aliases are rejected. Failure here is non-fatal for the core drag-install flow.
layout_applescript='
on run argv
  set mdir to item 1 of argv
  tell application "Finder"
    activate
    open (POSIX file mdir as alias)
    delay 2
    set w to window 1
    set current view of w to icon view
    try
      set toolbar visible of w to false
    end try
    try
      set statusbar visible of w to false
    end try
    set bounds of w to {200, 120, 860, 520}
    set opts to icon view options of w
    set arrangement of opts to not arranged
    set icon size of opts to 128
    set position of item "Lumen.app" of w to {145, 104}
    set position of item "Applications" of w to {387, 104}
    try
      set background picture of opts to (POSIX file (mdir & "/.background/background.png"))
    end try
    delay 2
    set b to bounds of w
    set p1 to position of item "Lumen.app" of w
    set p2 to position of item "Applications" of w
    try
      close w
    end try
    delay 1
    return "bounds={" & (item 1 of b) & "," & (item 2 of b) & "," & (item 3 of b) & "," & (item 4 of b) & "} Lumen={" & (item 1 of p1) & "," & (item 2 of p1) & "} Applications={" & (item 1 of p2) & "," & (item 2 of p2) & "}"
  end tell
end run
'
set +e
layout_report="$(printf '%s' "$layout_applescript" | osascript - "$mount_dir" 2>&1)"
layout_rc=$?
set -e
if [[ $layout_rc -eq 0 ]]; then
  echo "DMG Finder layout applied: $layout_report"
else
  echo "Warning: Finder layout AppleScript failed (rc=$layout_rc): $layout_report" >&2
  echo "Continuing (Lumen.app and Applications -> /Applications are still inside the DMG)." >&2
fi

# 4. Flush and detach RW image, then compress to UDZO.
sync
detached=0
for _ in 1 2 3 4 5; do
  if hdiutil detach "$rw_dev" -quiet 2>/dev/null; then
    detached=1
    rw_dev=""
    break
  fi
  sleep 2
done
if [[ "$detached" != "1" ]]; then
  hdiutil detach "$rw_dev" -force -quiet
  rw_dev=""
fi

hdiutil convert "$rw_dmg" -format UDZO -imagekey zlib-level=9 -ov -o "$dmg_out" >/dev/null 2>&1
[[ -f "$dmg_out" ]] || { echo "DMG was not created at $dmg_out" >&2; exit 1; }

# 5. Verify final DMG by mounting read-only and checking contents and code signature.
hdiutil attach "$dmg_out" -readonly -nobrowse -noverify -mountpoint "$verify_mount" -plist > "$workdir/verify.plist" 2>/dev/null
verify_dev="$(read_plist_field "$workdir/verify.plist" dev-entry)"
ok=1
[[ -d "$verify_mount/Lumen.app" ]] || { echo "DMG verification failed: Lumen.app missing" >&2; ok=0; }
[[ -L "$verify_mount/Applications" ]] || { echo "DMG verification failed: Applications symlink missing" >&2; ok=0; }
[[ "$(readlink "$verify_mount/Applications" 2>/dev/null || true)" == "/Applications" ]] || { echo "DMG verification failed: Applications does not point to /Applications" >&2; ok=0; }
[[ -f "$verify_mount/.DS_Store" ]] || { echo "DMG verification failed: .DS_Store missing" >&2; ok=0; }
codesign --verify --deep --strict "$verify_mount/Lumen.app" || { echo "DMG verification failed: codesign invalid inside DMG" >&2; ok=0; }

if [[ -n "$verify_dev" ]]; then
  hdiutil detach "$verify_dev" -quiet 2>/dev/null || hdiutil detach "$verify_dev" -force -quiet 2>/dev/null || true
  verify_dev=""
fi
[[ "$ok" == "1" ]] || exit 1

echo "Verified DMG with Lumen.app, Applications -> /Applications and .DS_Store: $dmg_out"
