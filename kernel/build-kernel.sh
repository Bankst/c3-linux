#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build the kernel and the DTBs for the Crestron i.MX53 units: the base of
# kernel/KERNEL_REV with kernel/patches/.
#
#   kernel/build-kernel.sh [--src DIR] <work-dir> <out-dir>
#
# The config is imx_v6_v7_defconfig + tsx-xx50.config + dmps3.config. The
# root file system has no modules, so the drivers are built in.
# --src DIR   build this kernel checkout as it is (no fetch, no patches)
# <work-dir>  gets the kernel tree (work-dir/linux) and the build tree
# <out-dir>   gets zImage, imx53-crestron-dmps3-4k-100-c.dtb,
#             imx53-crestron-dmps3-4k-150-c.dtb, imx53-crestron-cp3n.dtb,
#             kernel.config and kernel.release
# Env: IMAGE  the docker image with the cross compiler (default
#             c3-linux-build, from ci/Dockerfile)
#      JOBS   make -j (default: the number of CPUs)
#
# Memory plan of the U-Boot "bootz" command: zImage 0x70800000, DTB
# 0x71f00000, and the kernel unpacks to 0x70008000. When the kernel (up to
# _end) reaches the zImage, the decompressor moves the zImage to the kernel
# end first. The script stops with an error if a part reaches the next one.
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
DTBS="imx53-crestron-dmps3-4k-100-c.dtb imx53-crestron-dmps3-4k-150-c.dtb imx53-crestron-cp3n.dtb"
PHYS=$((0x70000000))
ZADDR=$((0x70800000))
DTBADDR=$((0x71f00000))
DTBEND=$((0x72000000))
# Room for the stack and the heap of the decompressor after a move
ZSLACK=$((1024 * 1024))

if [ -z "$SRC" ]; then
	SRC=$WORK/linux
	"$REPO/tools/fetch-tree.sh" "$HERE/KERNEL_REV" "$SRC"
fi
SRC=$(cd "$SRC" && pwd)
FRAG=$SRC/arch/arm/configs/dmps3.config
[ -f "$FRAG" ] || { echo "ERROR: $SRC has no arch/arm/configs/dmps3.config" >&2; exit 1; }
B=$WORK/build-kernel
echo "== kernel $(git -C "$SRC" log -1 --format='%h %s' 2>/dev/null || echo "$SRC")"

# Built each time: the layer cache makes it fast, and a changed Dockerfile
# takes effect.
docker build -q -t "$IMAGE" -f "$REPO/ci/Dockerfile" "$REPO/ci" > /dev/null
run() {
	docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$SRC:$SRC" -v "$WORK:$WORK" -w "$SRC" "$IMAGE" sh -euc "$1"
}
MK="make -s O=$B ARCH=arm CROSS_COMPILE=arm-linux-gnueabihf- KBUILD_BUILD_USER=build KBUILD_BUILD_HOST=c3-linux LOCALVERSION= -j$JOBS"

echo "== configure: imx_v6_v7_defconfig + tsx-xx50.config + dmps3.config"
mkdir -p "$B"
run "$MK imx_v6_v7_defconfig tsx-xx50.config dmps3.config" > "$WORK/kernel-config.log" 2>&1 ||
	{ cat "$WORK/kernel-config.log" >&2; exit 1; }
BAD=0
while IFS= read -r l; do
	case $l in
	CONFIG_*=*) grep -qx -- "$l" "$B/.config" || { echo "ERROR: not in .config: $l" >&2; BAD=1; };;
	"# CONFIG_"*" is not set") s=${l#\# }; s=${s%% *}; ! grep -q "^$s=" "$B/.config" || { echo "ERROR: set in .config: $s" >&2; BAD=1; };;
	esac
done < "$FRAG"
[ $BAD -eq 0 ] || exit 1
echo "== build zImage and $DTBS (-j$JOBS)"
run "$MK zImage $(for d in $DTBS; do printf 'nxp/imx/%s ' $d; done)"

REL=$(cat "$B/include/config/kernel.release")
echo "$REL" > "$OUT/kernel.release"
cp "$B/.config" "$OUT/kernel.config"
cp "$B/arch/arm/boot/zImage" "$OUT/zImage"
# The card gets every imx53-crestron-*.dtb of out-dir: remove the DTBs of
# an earlier build first.
rm -f "$OUT"/imx53-crestron-*.dtb
for d in $DTBS; do cp "$B/arch/arm/boot/dts/nxp/imx/$d" "$OUT/$d"; done

echo "== check the memory plan"
ZSZ=$(stat -c %s "$OUT/zImage")
DSZ=$(for d in $DTBS; do stat -c %s "$OUT/$d"; done | sort -n | tail -n 1)
END=$(awk '$3 == "_end" {print $1}' "$B/System.map")
TEXT=$(awk '$3 == "_text" {print $1}' "$B/System.map")
[ -n "$END" ] && [ -n "$TEXT" ] || { echo "ERROR: no _end or _text in System.map" >&2; exit 1; }
KEND=$((0x$END - (0x$TEXT & ~0xfffff) + PHYS))
ZEND=$((ZADDR + ZSZ))
if [ "$KEND" -gt "$ZADDR" ]; then
	ZTOP=$((KEND + ZSZ + ZSLACK))
	printf 'kernel 0x70008000-0x%x reaches the zImage at 0x%x: the zImage moves to 0x%x-0x%x\n' "$KEND" "$ZADDR" "$KEND" "$ZTOP"
else
	ZTOP=$((ZEND + ZSLACK))
	printf 'kernel 0x70008000-0x%x ends below the zImage at 0x%x\n' "$KEND" "$ZADDR"
fi
[ "$ZTOP" -le "$DTBADDR" ] || { echo "ERROR: the kernel or the zImage reaches the DTB" >&2; exit 1; }
[ $((DTBADDR + DSZ)) -le "$DTBEND" ] || { echo "ERROR: the DTB is larger than 1 MiB" >&2; exit 1; }
printf 'free: %d KiB below the DTB\n' $(((DTBADDR - ZTOP) / 1024))
echo "== kernel $REL: $OUT"
