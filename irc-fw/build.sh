#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build the IR controller firmware: run the host tests, then build the
# images.
#
#   irc-fw/build.sh <work-dir> <out-dir>
#
# <work-dir>  gets the build files
# <out-dir>   gets irc-fw/irc-a.bin and irc-fw/irc-b.bin (updates from
#             Linux, in the root file system) and irc-fw/irc-swd.bin (the
#             first load by SWD)
# Env: IRC_IMAGE  the docker image with the compiler (default
#                 c3-linux-irc, from ci/Dockerfile.irc)
set -eu
[ $# -eq 2 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
WORK=$(mkdir -p "$1" && cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
IRC_IMAGE=${IRC_IMAGE:-c3-linux-irc}

docker build -q -t "$IRC_IMAGE" -f "$REPO/ci/Dockerfile.irc" "$REPO/ci" > /dev/null
echo "== irc-fw: tests and build"
docker run --rm -u "$(id -u):$(id -g)" -v "$HERE:/src:ro" -v "$WORK:/work" "$IRC_IMAGE" sh -euc "
	rm -rf /work/src
	mkdir /work/src
	cp -r /src/Makefile /src/src /src/test /src/tools /work/src/
	make -C /work/src test fw
"
mkdir -p "$OUT/irc-fw"
for f in irc-a.bin irc-b.bin irc-swd.bin; do
	cp "$WORK/src/out/$f" "$OUT/irc-fw/$f"
done
echo "== irc-fw: $(stat -c %s "$OUT/irc-fw/irc-a.bin") bytes for each slot"
