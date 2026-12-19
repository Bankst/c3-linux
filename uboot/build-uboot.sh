#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build U-Boot for the Crestron i.MX53 units (DMPS3-4K-100-C, CP3N): the
# base of uboot/UBOOT_REV with uboot/patches/, crestron_dmps3_defconfig.
#
#   uboot/build-uboot.sh [--src DIR] <work-dir> <out-dir>
#
# One U-Boot serves both units. It finds the board at run time (I2C3 0x74)
# and selects the DTB of the board.
# --src DIR   build this U-Boot checkout as it is (no fetch, no patches)
# <work-dir>  gets the U-Boot tree (work-dir/u-boot) and the build tree
# <out-dir>   gets u-boot.imx (card offset 0x400), u-boot.env (the default
#             environment as text) and u-boot.config
# Env: IMAGE  the docker image with the cross compiler (default
#             c3-linux-build, from ci/Dockerfile)
#      JOBS   make -j (default: the number of CPUs)
# SOURCE_DATE_EPOCH is the commit time of the tree, so a build of the same
# commit gives the same bytes.
set -eu
usage() { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
SRC=
while [ $# -gt 0 ]; do
	case "$1" in
	--src) [ $# -ge 2 ] || usage; SRC=$2; shift 2;;
	-*) usage;;
	*) break;;
	esac
done
[ $# -eq 2 ] || usage
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
WORK=$(mkdir -p "$1" && cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
IMAGE=${IMAGE:-c3-linux-build}
JOBS=${JOBS:-$(nproc)}
LIMIT=$((0x80000))	# the EBOOT configuration block starts at 0x80400

if [ -z "$SRC" ]; then
	SRC=$WORK/u-boot
	"$REPO/tools/fetch-tree.sh" "$HERE/UBOOT_REV" "$SRC"
fi
SRC=$(cd "$SRC" && pwd)
[ -f "$SRC/board/crestron/dmps3/dmps3.c" ] || { echo "ERROR: $SRC has no board/crestron/dmps3" >&2; exit 1; }
EPOCH=$(git -C "$SRC" log -1 --format=%ct)
echo "== U-Boot $(git -C "$SRC" log -1 --format='%h %s')"

# Built each time: the layer cache makes it fast, and a changed Dockerfile
# takes effect.
docker build -q -t "$IMAGE" -f "$REPO/ci/Dockerfile" "$REPO/ci" > /dev/null
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$SRC:/src" -v "$WORK:/w" -v "$OUT:/out" \
	-e JOBS="$JOBS" -e SOURCE_DATE_EPOCH="$EPOCH" "$IMAGE" sh -euc '
	git config --global --add safe.directory /src
	B=/w/build-uboot
	M="make -s -C /src O=$B CROSS_COMPILE=arm-linux-gnueabihf-"
	rm -rf $B
	$M crestron_dmps3_defconfig
	$M -j"$JOBS"
	$M u-boot-initial-env
	cp $B/u-boot-dtb.imx /out/u-boot.imx
	cp $B/u-boot-initial-env /out/u-boot.env
	cp $B/.config /out/u-boot.config
	echo "   $(grep -a -m1 -o "U-Boot 20[0-9][0-9][.][0-9]*[^ ]*" $B/u-boot.bin | head -n 1)"
'
SZ=$(stat -c %s "$OUT/u-boot.imx")
[ "$SZ" -le "$LIMIT" ] || { echo "ERROR: u-boot.imx is $SZ bytes, the limit is $LIMIT" >&2; exit 1; }
echo "== u-boot.imx: $SZ bytes"
