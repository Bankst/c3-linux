#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build c3-update: run the unit tests on the build host, then build the static
# armv7 musl binary for the units.
#
#   c3-update/build.sh <work-dir> <out-dir>
#
# <work-dir>  gets the cargo cache and the target folder
# <out-dir>   gets c3-update (the armv7 binary)
# Env: RUST_IMAGE  the docker image with Rust (default c3-linux-rust, from
#                  ci/Dockerfile.rust)
# Cargo.lock fixes the versions of the crates (cargo --locked).
set -eu
[ $# -eq 2 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
WORK=$(mkdir -p "$1" && cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
RUST_IMAGE=${RUST_IMAGE:-c3-linux-rust}
T=armv7-unknown-linux-musleabihf

docker build -q -t "$RUST_IMAGE" -f "$REPO/ci/Dockerfile.rust" "$REPO/ci" > /dev/null
mkdir -p "$WORK/cargo" "$WORK/target"
echo "== c3-update: tests and the $T build"
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -e CARGO_HOME=/cargo -e CARGO_TARGET_DIR=/target \
	-v "$HERE:/src:ro" -v "$WORK/cargo:/cargo" -v "$WORK/target:/target" -w /src "$RUST_IMAGE" sh -euc "
	H=\$(rustc -vV | sed -n 's/^host: //p')
	cargo test --release --locked --target \$H
	cargo build --release --locked --target $T
"
cp "$WORK/target/$T/release/c3-update" "$OUT/c3-update"
echo "== c3-update: $(stat -c %s "$OUT/c3-update") bytes"
