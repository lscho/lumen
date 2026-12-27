#!/usr/bin/env bash
# Package a Linux release binary and the shared application logo.
set -euo pipefail

target="${1:-x86_64-unknown-linux-gnu}"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | head -1)"
binary="$root/target/$target/release/ai-image-workbench"
bundle_root="$root/target/$target/release/bundle"
archive="$bundle_root/Lumen-$version-linux-x64.tar.gz"
staging="$bundle_root/Lumen-$version-linux-x64"

[[ -x "$binary" ]] || { echo "Missing release binary: $binary" >&2; exit 1; }
rm -rf "$staging" "$archive"
mkdir -p "$staging"
cp "$binary" "$staging/Lumen"
cp "$root/assets/lumen-logo.png" "$staging/lumen-logo.png"
cp "$root/README.md" "$staging/README.md"
tar -C "$bundle_root" -czf "$archive" "$(basename "$staging")"
echo "Created $archive"
