#!/usr/bin/env bash
# Fail when a binary requires a glibc version newer than GLIBC_FLOOR (2.28).
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/baseline.env"

binary="${1:?Usage: verify-baseline.sh <binary>}"
[[ -f "$binary" ]] || { echo "Missing binary: $binary" >&2; exit 2; }

max_glibc="$(objdump -T "$binary" 2>/dev/null | grep -o 'GLIBC_[0-9.]*' | sed 's/^GLIBC_//' | sort -u -t. -k1,1n -k2,2n | tail -1 || true)"
if [[ -z "$max_glibc" ]]; then
  echo "Could not read GLIBC symbol versions from $binary" >&2
  exit 1
fi

awk -v have="$max_glibc" -v floor="$GLIBC_FLOOR" -v bin="$binary" 'BEGIN {
  split(have, h, "."); split(floor, f, ".");
  if (h[1] > f[1] || (h[1] == f[1] && h[2] > f[2])) {
    printf "glibc %s required by %s exceeds baseline %s\n", have, bin, floor > "/dev/stderr";
    exit 1;
  }
}'
echo "glibc baseline OK: max required GLIBC_$max_glibc <= $GLIBC_FLOOR"
