#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Make the SD card image for the Crestron i.MX53 units (DMPS3-4K-100-C,
# DMPS3-4K-150-C, CP3N). Run it as root in the build container (build.sh does this).
#
#   [PUBLIC=1] [AUTHORIZED_KEYS=<file>] [TRUST=<dir>] [VERSION=<name>] \
#     image/mkcard.sh <in-dir> <out.img> [<unit-config.bin>]
#
# <in-dir> holds u-boot.imx, zImage, imx53-crestron-*.dtb and rootfs.tar.
# It also gets rootfs.ext4, the root file system of a slot (for an update
# bundle, build.sh).
# The image needs a login, so give one of these (or both):
#   AUTHORIZED_KEYS=<file>  the SSH public keys for root (Dropbear port 22,
#                           OpenSSH port 2222, keys only)
#   PUBLIC=1                an image to give to other persons: root logs in
#                           with the password "root" on the consoles and
#                           over SSH
# <unit-config.bin>: the 4 KiB at card offset 0x80400 of a backup of the
# stock card of the target unit (the EBOOT configuration with the MAC of
# the unit). Without it the block is zero: U-Boot then uses the MAC from
# the fuses or a random one, and the c3-mac service keeps a random MAC in
# /etc/c3-mac. Never give a unit-config.bin with a public image.
# TRUST=<dir>: the minisign public keys (*.pub) for the update bundles
# (/etc/c3-update/keys). VERSION: the name of the build (/etc/c3-release).
#
# Layout (slot a holds the system, slot b is empty until an update):
#   0x000000  MBR, disk id 0x43334d58
#   0x000400  U-Boot (at most 0x80000 bytes)
#   0x080400  EBOOT configuration of the unit (4 KiB)
#   0x100000  the A/B slot state (one sector: slot a is good)
#   16 MiB    p1 FAT32 "C3BOOT" 64 MiB: a/ (zImage, the DTBs, version),
#             b/, c3.txt (U-Boot settings, image/c3.txt)
#   80 MiB    p2 ext4 "c3root" 1 GiB: the root file system of slot a
#   1104 MiB  p3 1 GiB: the root file system of slot b
#   2128 MiB  p4 ext4 "c3data" to the end: the data of the unit (c3-init)
# Env: SECTORS  the image size in 512-byte sectors (default: the 4 GB cards
#               of the known units)
set -eu
[ $# -ge 2 ] && [ $# -le 3 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
IN=$1
OUT=$2
UNIT=${3:-}
SECTORS=${SECTORS:-7774208}
PUBLIC=${PUBLIC:-0}
TRUST=${TRUST:-}
VERSION=${VERSION:-c3-linux}
ROOT_MIB=1024
KEYS=${AUTHORIZED_KEYS:-}
[ "$PUBLIC" = 1 ] || [ -n "$KEYS" ] || { echo "ERROR: give AUTHORIZED_KEYS=<file> or PUBLIC=1, else nobody can log in" >&2; exit 2; }
[ -z "$KEYS" ] || [ -s "$KEYS" ] || { echo "ERROR: $KEYS is empty" >&2; exit 1; }
[ "$PUBLIC" != 1 ] || [ -z "$UNIT" ] || { echo "ERROR: a public image gets no unit-config.bin" >&2; exit 2; }
for f in u-boot.imx zImage imx53-crestron-dmps3-4k-100-c.dtb imx53-crestron-dmps3-4k-150-c.dtb \
	imx53-crestron-cp3n.dtb rootfs.tar; do
	[ -s "$IN/$f" ] || { echo "ERROR: no $IN/$f" >&2; exit 1; }
done

W=$(mktemp -d)
trap 'rm -rf "$W"' EXIT

echo "== root file system"
R=$W/root
mkdir "$R"
tar -x -p --numeric-owner -f "$IN/rootfs.tar" -C "$R"
for d in dev proc sys run tmp boot data; do mkdir -p "$R/$d"; done
echo "$VERSION" > "$R/etc/c3-release"
if [ -n "$TRUST" ]; then
	install -d "$R/etc/c3-update/keys"
	for k in "$TRUST"/*.pub; do
		[ -f "$k" ] || continue
		install -m 644 "$k" "$R/etc/c3-update/keys/"
		echo "   update key: $(basename "$k")"
	done
fi
[ -n "$(ls "$R/etc/c3-update/keys" 2>/dev/null)" ] ||
	echo "   no update keys: the image accepts no update bundle"
chmod 1777 "$R/tmp"
# State of each unit, made at the first start: logs, SSH host keys, the
# OpenRC dependency cache (a unit with no set clock can judge a stale cache
# newer than the scripts), the MAC, the Node-RED secret, other flows than
# the "Start here" tab of the image, the c3hwd settings, random seeds.
find "$R/var/log" -type f -exec truncate -s 0 {} +
rm -f "$R/etc/ssh/ssh_host_"* "$R/etc/dropbear/"*_host_key* "$R/etc/c3-mac" "$R/etc/shadow-" \
	"$R/var/lib/c3hwd/settings.json" "$R/root/.ash_history"
rm -rf "$R/lib/rc/cache/"* "$R/var/lib/seedrng/"* "$R/var/lib/chrony/"* "$R/var/lib/node-red/context"
(cd "$R/var/lib/node-red" && rm -f .config.runtime.json .config.users.json* \
	flows.json.* .flows.json.backup flows_cred.json .flows_cred.json.backup)
: > "$R/etc/resolv.conf"
echo c3 > "$R/etc/hostname"

if [ -n "$KEYS" ]; then
	echo "   SSH keys for root: $(grep -c . "$KEYS")"
	install -d -m 700 "$R/root/.ssh"
	install -m 600 "$KEYS" "$R/root/.ssh/authorized_keys"
fi
if [ "$PUBLIC" = 1 ]; then
	echo "   public image: root password \"root\""
	H=$(openssl passwd -6 root)
	sed -i "s|^root:[^:]*:|root:$H:|" "$R/etc/shadow"
	sed -i 's|^DROPBEAR_OPTS=.*|DROPBEAR_OPTS=""|' "$R/etc/conf.d/dropbear"
	sed -i -e 's|^PermitRootLogin .*|PermitRootLogin yes|' \
		-e 's|^PasswordAuthentication .*|PasswordAuthentication yes|' \
		"$R/etc/ssh/sshd_config.d/10-c3.conf"
	cat > "$R/etc/motd" <<'MOTD'
c3-linux test image (DMPS3-4K-100-C, DMPS3-4K-150-C, CP3N): Alpine Linux, c3hwd, Node-RED

The root password is "root". Change it: passwd

The MAC of eth0 is random until you set the MAC of the unit:
  c3-mac                        show the MAC
  c3-mac set aa:bb:cc:dd:ee:ff  set the MAC (then reboot)
The CP3N gets its MAC from the router module.

Node-RED: http://<address>:1880 (editor), http://<address>:1880/dashboard
Hardware daemon log: /var/log/c3hwd.log

MOTD
fi
# Node-RED owns its directory (the uid and gid of nodered in the rootfs).
NR=$(awk -F: '$1 == "nodered" {print $3 ":" $4}' "$R/etc/passwd")
[ -n "$NR" ] || { echo "ERROR: no user nodered in the rootfs" >&2; exit 1; }
chown -R "$NR" "$R/var/lib/node-red"

P1_START=$((16 * 2048))
P1_SECTORS=$((64 * 2048))
P2_START=$((80 * 2048))
ROOT_SECTORS=$((ROOT_MIB * 2048))
P3_START=$((P2_START + ROOT_SECTORS))
P4_START=$((P3_START + ROOT_SECTORS))
P4_SECTORS=$((SECTORS - P4_START))
[ $P4_SECTORS -ge $((256 * 2048)) ] || { echo "ERROR: $SECTORS sectors leave too little for the data partition" >&2; exit 1; }
mke2fs -q -t ext4 -L c3root -d "$R" -E root_owner=0:0 "$IN/rootfs.ext4" ${ROOT_MIB}M
echo "   rootfs.ext4: $(du -k "$IN/rootfs.ext4" | cut -f1) KiB used of $ROOT_MIB MiB"

echo "== data partition"
mke2fs -q -t ext4 -L c3data "$W/p4.img" $((P4_SECTORS / 2))k

echo "== boot partition"
mkfs.vfat -F 32 -n C3BOOT -C "$W/p1.img" $((P1_SECTORS / 2)) > /dev/null
echo "$VERSION" > "$W/version"
mmd -i "$W/p1.img" ::/a ::/b
mcopy -i "$W/p1.img" "$IN/zImage" "$IN"/imx53-crestron-*.dtb "$W/version" ::/a/
mcopy -i "$W/p1.img" "$HERE/c3.txt" ::/

echo "== card"
rm -f "$OUT"
truncate -s $((SECTORS * 512)) "$OUT"
sfdisk -q "$OUT" <<EOP
label: dos
label-id: 0x43334d58
start=$P1_START, size=$P1_SECTORS, type=c
start=$P2_START, size=$ROOT_SECTORS, type=83
start=$P3_START, size=$ROOT_SECTORS, type=83
start=$P4_START, size=$P4_SECTORS, type=83
EOP
UB=$(stat -c %s "$IN/u-boot.imx")
[ "$UB" -le $((0x80000)) ] || { echo "ERROR: U-Boot is $UB bytes, the limit is 0x80000" >&2; exit 1; }
dd if="$IN/u-boot.imx" of="$OUT" bs=1024 seek=1 conv=notrunc status=none
if [ -n "$UNIT" ]; then
	[ "$(stat -c %s "$UNIT")" = 4096 ] || { echo "ERROR: $UNIT is not 4 KiB" >&2; exit 1; }
	dd if="$UNIT" of="$OUT" bs=1024 seek=$((0x80400 / 1024)) count=4 conv=notrunc status=none
	echo "   EBOOT configuration block of the unit copied"
fi
# The slot state (U-Boot dmps3.env c3_ab_select, c3-update state.rs)
printf 'c3_ab=1\nc3_slot=a\n' | dd of="$OUT" bs=512 seek=$((0x800)) conv=notrunc,sync status=none
dd if="$W/p1.img" of="$OUT" bs=512 seek=$P1_START conv=notrunc,sparse status=none
dd if="$IN/rootfs.ext4" of="$OUT" bs=512 seek=$P2_START conv=notrunc,sparse status=none
dd if="$W/p4.img" of="$OUT" bs=512 seek=$P4_START conv=notrunc,sparse status=none
echo "== done: $OUT"
