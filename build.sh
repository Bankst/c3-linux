#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build the card image and the update bundle for the Crestron i.MX53 units
# from source: U-Boot, the kernel, c3hwd, c3-update, the IR controller
# firmware, the root file system, the card image and the bundle.
#
#   ./build.sh [--public] [--keys <file>] [--unit <unit-config.bin>]
#              [--sign <key>] [--trust <file.pub>]... <work-dir> <out-dir>
#
# --public        an image to give to other persons (root password "root")
# --keys <file>   SSH public keys for root (an image for your own units)
# --unit <file>   the EBOOT configuration block of one unit, with its MAC
#                 (image/mkcard.sh). Not with --public.
# --sign <key>    sign an update bundle with the minisign key <key>.key
#                 (made with "minisign -G -W", no password) and trust
#                 <key>.pub in the image
# --trust <file>  also trust this minisign public key for update bundles
#                 (repeat for more keys)
# <work-dir>      the source trees, the build trees and the caches
# <out-dir>       gets <version>.img.zst (the card image), <version>.c3up
#                 (the update bundle, with --sign), their .sha256 files and
#                 the parts (u-boot.imx, zImage, the DTBs, c3hwd, c3-update,
#                 irc-fw/, rootfs.tar, rootfs.ext4)
# Give --public, --keys or both. An image without a trusted key accepts no
# update bundle. Needs docker, git, zstd and an armv7 container runtime
# (qemu-user binfmt on a host that is not arm).
# Env: SKIP="uboot kernel c3hwd c3-update irc-fw rootfs"  skip these steps and use
#      the parts of an earlier run in <out-dir>
#      VERSION  the name of the build (default c3-linux-<UTC date>-<time>)
set -eu
usage() { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
abs() { echo "$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"; }
PUBLIC=0 KEYS= UNIT= SIGN= TRUSTS=
while [ $# -gt 0 ]; do
	case "$1" in
	--public) PUBLIC=1; shift;;
	--keys) [ $# -ge 2 ] || usage; KEYS=$(abs "$2"); shift 2;;
	--unit) [ $# -ge 2 ] || usage; UNIT=$(abs "$2"); shift 2;;
	--sign) [ $# -ge 2 ] || usage; SIGN=$(abs "$2"); shift 2;;
	--trust) [ $# -ge 2 ] || usage; TRUSTS="$TRUSTS $(abs "$2")"; shift 2;;
	-*) usage;;
	*) break;;
	esac
done
[ $# -eq 2 ] || usage
[ "$PUBLIC" = 1 ] || [ -n "$KEYS" ] || { echo "ERROR: give --public or --keys <file>" >&2; exit 2; }
if [ -n "$SIGN" ]; then
	[ -s "$SIGN.key" ] && [ -s "$SIGN.pub" ] || { echo "ERROR: no $SIGN.key and $SIGN.pub" >&2; exit 2; }
	TRUSTS="$TRUSTS $SIGN.pub"
fi
for t in $TRUSTS; do [ -s "$t" ] || { echo "ERROR: no $t" >&2; exit 2; }; done
REPO=$(cd "$(dirname "$0")" && pwd)
WORK=$(mkdir -p "$1" && cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
IMAGE=${IMAGE:-c3-linux-build}
SKIP=${SKIP:-}
VERSION=${VERSION:-c3-linux-$(date -u +%Y%m%d-%H%M)}
skip() { case " $SKIP " in *" $1 "*) echo "== skip $1"; return 0;; esac; return 1; }

skip uboot || "$REPO/uboot/build-uboot.sh" "$WORK" "$OUT"
skip kernel || "$REPO/kernel/build-kernel.sh" "$WORK" "$OUT"
skip c3hwd || "$REPO/c3hwd/build.sh" "$WORK/c3hwd" "$OUT"
skip c3-update || "$REPO/c3-update/build.sh" "$WORK/c3-update" "$OUT"
skip irc-fw || "$REPO/irc-fw/build.sh" "$WORK/irc-fw" "$OUT"
skip rootfs || "$REPO/rootfs/mkrootfs.sh" "$OUT" "$OUT"

echo "== card image $VERSION"
# Built each time: the layer cache makes it fast, and a changed Dockerfile
# takes effect.
docker build -q -t "$IMAGE" -f "$REPO/ci/Dockerfile" "$REPO/ci" > /dev/null
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
mkdir "$T/trust"
for t in $TRUSTS; do cp "$t" "$T/trust/"; done
set --
[ -z "$KEYS" ] || set -- "$@" -v "$KEYS:/keys:ro" -e AUTHORIZED_KEYS=/keys
[ -z "$UNIT" ] || set -- "$@" -v "$UNIT:/unit.bin:ro"
docker run --rm -v "$REPO:/repo:ro" -v "$OUT:/out" -v "$T/trust:/trust:ro" -e TRUST=/trust \
	-e VERSION="$VERSION" -e PUBLIC="$PUBLIC" -e OWNER="$(id -u):$(id -g)" "$@" "$IMAGE" sh -euc "
	sh /repo/image/mkcard.sh /out /out/$VERSION.img ${UNIT:+/unit.bin}
	chown \$OWNER /out/$VERSION.img /out/rootfs.ext4
"
rm -f "$OUT/$VERSION.img.zst"
zstd -q -T0 -19 --rm "$OUT/$VERSION.img" -o "$OUT/$VERSION.img.zst"
(cd "$OUT" && sha256sum "$VERSION.img.zst" > "$VERSION.img.zst.sha256")
echo "== done: $OUT/$VERSION.img.zst ($(stat -c %s "$OUT/$VERSION.img.zst") bytes)"

if [ -z "$SIGN" ]; then
	echo "== no update bundle (no --sign)"
	exit 0
fi
echo "== update bundle $VERSION.c3up"
# c3-update/src/manifest.rs has the format. The files go into the bundle
# in this order: manifest, manifest.minisig, the root file system, the
# rest.
B=$T/bundle
mkdir "$B"
zstd -q -T0 -19 "$OUT/rootfs.ext4" -o "$B/rootfs.ext4.zst"
cp "$OUT/zImage" "$OUT"/imx53-crestron-*.dtb "$B/"
FILES="rootfs.ext4.zst zImage $(cd "$B" && ls imx53-crestron-*.dtb)"
{
	echo "c3-update-bundle 1"
	echo "version $VERSION"
	for f in $FILES; do
		echo "file $f $(stat -c %s "$B/$f") $(sha256sum "$B/$f" | cut -d ' ' -f 1)"
	done
	echo "rootfs rootfs.ext4.zst $(stat -c %s "$OUT/rootfs.ext4") $(sha256sum "$OUT/rootfs.ext4" | cut -d ' ' -f 1)"
} > "$B/manifest"
docker run --rm -u "$(id -u):$(id -g)" -v "$B:/b" -v "$SIGN.key:/sign.key:ro" "$IMAGE" \
	minisign -S -s /sign.key -m /b/manifest -x /b/manifest.minisig -t "$VERSION" > /dev/null
rm -f "$OUT/$VERSION.c3up"
tar --format=ustar --owner=0 --group=0 --numeric-owner --mtime=@0 -C "$B" \
	-cf "$OUT/$VERSION.c3up" manifest manifest.minisig $FILES
(cd "$OUT" && sha256sum "$VERSION.c3up" > "$VERSION.c3up.sha256")
echo "== done: $OUT/$VERSION.c3up ($(stat -c %s "$OUT/$VERSION.c3up") bytes)"
