#!/usr/bin/env bash
# Verify that feeds and packages signed by scripts/sign_updates.mjs (Node crypto)
# pass Ed25519 signature verification in the Rust client (ed25519-dalek).
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

input="$workdir/in"
output="$workdir/out"
mkdir -p "$input"
version="$(sed -n 's/^version = "\([^"]*\)"$/\1/p' "$root/Cargo.toml" | head -1)"

printf 'fake arm64 dmg' > "$input/Lumen-$version-macos-arm64.dmg"
printf 'fake nsis package payload' > "$input/Lumen-$version-windows-x64-setup.exe"
printf 'fake appimage payload' > "$input/Lumen-$version-linux-x86_64.AppImage"
head -c 8192 /dev/urandom > "$input/Lumen-$version-macos-arm64.zip"
head -c 4096 /dev/urandom > "$input/Lumen-$version-macos-x64.zip"

summary="$(node "$root/scripts/sign_updates.mjs" --input "$input" --output "$output" --version "$version" --ephemeral-key)"
node -e 'const s = JSON.parse(process.argv[1]); require("fs").writeFileSync(process.argv[2], s.publicKey + "\n");' "$summary" "$output/public-key.txt"
cp "$input"/* "$output"/

(
  cd "$output"
  if command -v sha256sum >/dev/null; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi
)
LUMEN_NODE_FIXTURE_DIR="$output" cargo test --offline --locked verifies_node_signed_fixtures_when_provided -- --nocapture
echo "Cross-language Node signing -> Rust verification OK"
