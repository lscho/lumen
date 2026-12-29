#!/usr/bin/env bash
# Run a build command inside the pinned manylinux_2_28 container so glibc never exceeds 2.28.
# Usage: bash scripts/linux/baseline.sh <target-triple> cargo build --release ...
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
source "$here/baseline.env"

target="${1:?target triple required as first argument}"
shift
machine="$(uname -m)"
image_name="BASELINE_IMAGE_$machine"
image="${!image_name:?no baseline image for $machine}"

cargo_home="${CARGO_HOME:-$HOME/.cargo}"
rustup_home="${RUSTUP_HOME:-$HOME/.rustup}"
container_home="$root/target/.baseline-home"
mkdir -p "$container_home"

# Only non-secret build variables are forwarded into the container.
passed=()
for name in CARGO_INCREMENTAL RUSTUP_TOOLCHAIN; do
  [[ -n "${!name+set}" ]] && passed+=(--env "$name")
done

exec docker run --rm --user "$(id -u):$(id -g)" \
  --volume "$root:$root" --volume "$cargo_home:$cargo_home" --volume "$rustup_home:$rustup_home" \
  --workdir "$root" \
  --env HOME="$container_home" --env CARGO_HOME="$cargo_home" --env RUSTUP_HOME="$rustup_home" \
  --env TARGET="$target" ${passed[@]+"${passed[@]}"} "$image" \
  bash -c 'export PATH="$CARGO_HOME/bin:/opt/rh/gcc-toolset-14/root/usr/bin:$PATH"; exec "$@"' bash "$@"
