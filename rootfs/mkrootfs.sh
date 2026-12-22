#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-or-later
# Build the root file system of the card image: Alpine 3.24 armv7 with
# OpenRC, c3hwd, the c3 services and Node-RED with Dashboard 2 and the c3
# nodes.
#
#   rootfs/mkrootfs.sh <bin-dir> <out-dir>
#
# <bin-dir> holds the armv7 binaries c3hwd and c3-update, and the IR
# controller images irc-fw/irc-a.bin and irc-fw/irc-b.bin.
#
# The build runs in an armv7 Alpine container (an arm64 host runs it
# natively, another host needs qemu-user binfmt), so the owners, the modes
# and the Node.js modules are those of the unit.
# The root file system of a slot is read-only. /sbin/c3-init puts the
# changes of /etc, /var/lib and /root and the logs on the data partition.
# The root account is locked and has no SSH key. image/mkcard.sh adds the
# login (an SSH key, or the password of a public image).
# Output in <out-dir>:
#   rootfs.tar       the root file system (numeric owners)
#   rootfs.manifest  the Alpine packages
# Env: ALPINE_IMAGE (default alpine:3.24)
# The versions of Node-RED, Dashboard 2 and their modules come from the lock
# files in rootfs/node-red/ (npm ci).
set -eu
[ $# -eq 2 ] || { awk 'NR > 2 && !/^#/ {exit} NR > 2 {print}' "$0"; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
REPO=$(cd "$HERE/.." && pwd)
BIN=$(cd "$1" && pwd)
OUT=$(mkdir -p "$2" && cd "$2" && pwd)
for b in c3hwd c3-update irc-fw/irc-a.bin irc-fw/irc-b.bin; do
	[ -s "$BIN/$b" ] || { echo "ERROR: no $b in $BIN" >&2; exit 1; }
done
ALPINE_IMAGE=${ALPINE_IMAGE:-alpine:3.24}

echo "== build the root file system (Alpine armv7)"
docker run --rm --platform linux/arm/v7 \
	-v "$REPO:/repo:ro" -v "$BIN/c3hwd:/c3hwd:ro" -v "$BIN/c3-update:/c3-update:ro" \
	-v "$BIN/irc-fw:/irc-fw:ro" -v "$OUT:/out" \
	-e OWNER="$(id -u):$(id -g)" "$ALPINE_IMAGE" sh -euc '
	apk add -q --no-cache tar nodejs npm python3 >/dev/null
	R=/tmp/root
	rm -rf $R; mkdir -p $R/etc/apk
	cat > $R/etc/apk/repositories <<EOR
https://dl-cdn.alpinelinux.org/alpine/v3.24/main
https://dl-cdn.alpinelinux.org/alpine/v3.24/community
EOR
	apk add -q --root $R --initdb --no-cache --repositories-file $R/etc/apk/repositories --keys-dir /etc/apk/keys \
		alpine-base alpine-keys busybox-mdev-openrc ifupdown-ng \
		dropbear dropbear-openrc dropbear-scp openssh-server openssh-sftp-server \
		i2c-tools libgpiod e2fsprogs e2fsprogs-extra dosfstools util-linux-misc sfdisk usbutils \
		chrony chrony-openrc python3 nodejs npm >/dev/null
	apk info -v --root $R | sort > /out/rootfs.manifest

	echo "== base configuration"
	echo c3 > $R/etc/hostname
	printf "127.0.0.1\tc3 localhost\n::1\t\tlocalhost\n" > $R/etc/hosts
	cat > $R/etc/network/interfaces <<EOR
auto lo
iface lo inet loopback

auto eth0
iface eth0 inet dhcp
EOR
	# The root of the slot (p2 or p3) stays read-only. The scratch folders
	# are tmpfs. c3-init mounts the data partition (p4) on /data.
	cat > $R/etc/fstab <<EOR
/dev/root	/	ext4	ro,noatime	0	0
/dev/mmcblk0p1	/boot	vfat	ro,noatime,nofail	0	2
tmpfs	/tmp	tmpfs	nosuid,nodev,mode=1777,size=64m	0	0
tmpfs	/var/tmp	tmpfs	nosuid,nodev,mode=1777,size=16m	0	0
tmpfs	/var/cache	tmpfs	nosuid,nodev,mode=755,size=16m	0	0
EOR
	mkdir -p $R/boot $R/data
	# /boot (FAT, no journal, the boot files of both slots) is read-only,
	# so a power cut cannot damage it. c3-update and c3-report mount it
	# read-write only for a short write. The fsck service checks it at
	# each start (pass 2: fsck.vfat repairs it).
	# The logs of the services have no rotation of their own: a job of
	# cron keeps each one below 1 MiB (c3-logtrim).
	install -D -m 755 /repo/rootfs/c3-logtrim $R/etc/periodic/15min/c3-logtrim
	# OpenRC must not unmount what c3-init mounted (/etc is in its list).
	echo "no_umounts=\"/var/lib:/root:/var/log:/data\"" >> $R/etc/conf.d/localmount
	for t in ttymxc0 ttyGS0; do grep -qx $t $R/etc/securetty || echo $t >> $R/etc/securetty; done
	printf "c3-linux (Alpine 3.24): c3hwd and Node-RED on a Crestron i.MX53 unit\n\n" > $R/etc/motd
	# Root: locked, no key. Dropbear (port 22) accepts keys only (-s).
	sed -i "s|^root:[^:]*:|root:*:|" $R/etc/shadow
	sed -i "s|^DROPBEAR_OPTS=.*|DROPBEAR_OPTS=\"-s\"|" $R/etc/conf.d/dropbear
	rm -f $R/etc/dropbear/*_host_key* $R/etc/ssh/ssh_host_*

	echo "== c3 userland"
	tar -C /repo/rootfs/overlay --owner=0 --group=0 -cf - . | tar -C $R -xf -
	install -m 755 /c3hwd $R/usr/local/bin/c3hwd
	install -m 755 /c3-update $R/usr/local/sbin/c3-update
	# Dropbear gives SSH commands no /usr/local folders in PATH.
	ln -s ../local/bin/c3hwd $R/usr/bin/c3hwd
	ln -s ../local/sbin/c3-update $R/usr/sbin/c3-update
	install -d $R/etc/c3-update/keys
	install -d $R/usr/local/lib/node-red-contrib-c3 $R/usr/local/share/c3hwd
	install -m 644 /repo/node-red-contrib-c3/c3.js /repo/node-red-contrib-c3/c3.html \
		/repo/node-red-contrib-c3/package.json $R/usr/local/lib/node-red-contrib-c3/
	# The flow templates: examples of the package (Import > Examples in the
	# editor). A new unit starts with the "Start here" tab only.
	X=$R/usr/local/lib/node-red-contrib-c3/examples
	install -d $X/DMPS3 $X/CP3N
	python3 -I /repo/rootfs/mkflows.py "$X/DMPS3/Dashboard.json" dmps3 >/dev/null
	python3 -I /repo/rootfs/mkflows.py "$X/DMPS3/Front panel.json" dmps3-front-panel >/dev/null
	python3 -I /repo/rootfs/mkflows.py "$X/DMPS3/Example - IR.json" dmps3-ir >/dev/null
	python3 -I /repo/rootfs/mkflows.py "$X/CP3N/Dashboard.json" cp3n >/dev/null
	python3 -I /repo/rootfs/mkflows.py "$X/CP3N/Example - inputs and relays.json" cp3n-example >/dev/null
	# The signal tables: one for each entry of the compatible lists, from
	# the family (joinmap-dmps3.tsv) to the model. c3hwd loads the tables
	# of the entries of its board. /etc/c3hwd takes local tables (c3hwd
	# joinmap.rs).
	for f in /repo/rootfs/joinmap*.tsv; do
		[ -f "$f" ] && install -m 644 "$f" $R/usr/local/share/c3hwd/
	done
	install -d $R/etc/c3hwd
	# The IR controller firmware of the DMPS3, for "c3hwd irc update". Nothing
	# installs it by itself, and the first load needs an SWD probe.
	install -d $R/usr/local/share/c3hwd/irc-fw
	install -m 644 /irc-fw/irc-a.bin /irc-fw/irc-b.bin $R/usr/local/share/c3hwd/irc-fw/

	echo "== services"
	svc() {
		lvl=$1; shift
		for s in "$@"; do
			[ -e $R/etc/init.d/$s ] || { echo "ERROR: no service $s"; exit 1; }
			mkdir -p $R/etc/runlevels/$lvl
			ln -sf /etc/init.d/$s $R/etc/runlevels/$lvl/$s
		done
	}
	# No hwclock and no modules: the kernel sets the clock from the RTC and
	# has no modules.
	svc sysinit sysfs devfs dmesg mdev
	svc boot bootmisc hostname sysctl syslog swclock fsck root localmount networking seedrng \
		c3-board c3-gadget c3-mac dmps3-fan
	svc default dropbear sshd crond chronyd \
		c3-report c3-router c3-usbnet c3hwd dmps3-usbnet node-red c3-confirm
	svc shutdown killprocs mount-ro savecache

	echo "== Node-RED (npm ci, this takes some minutes on qemu)"
	# A fixed uid and gid: the files of nodered on the data partition stay
	# valid after an update.
	chroot $R /bin/sh -c "addgroup -S -g 1880 nodered && adduser -S -D -H -u 1880 -h /var/lib/node-red -s /sbin/nologin -G nodered nodered"
	install -m 644 /repo/rootfs/node-red/runtime/package.json /repo/rootfs/node-red/runtime/package-lock.json $R/usr/local/lib/
	(cd $R/usr/local/lib && npm ci --omit=dev --no-audit --no-fund --loglevel=error)
	ln -sf ../lib/node_modules/node-red/red.js $R/usr/local/bin/node-red
	U=$R/var/lib/node-red
	install -d $U
	install -m 644 /repo/rootfs/node-red/userdir/package.json /repo/rootfs/node-red/userdir/package-lock.json $U/
	(cd $U && npm ci --omit=dev --no-audit --no-fund --loglevel=error)
	# The default settings of Node-RED, with telemetry off (no question in the editor).
	awk "/^    telemetry: \\{/ {t=1} t && /\\/\\/ enabled: true,/ {sub(/\\/\\/ enabled: true,/, \"enabled: false,\"); t=0} {print}" \
		$R/usr/local/lib/node_modules/node-red/settings.js > $U/settings.js
	grep -q "^        enabled: false," $U/settings.js || { echo "ERROR: telemetry setting not found in settings.js"; exit 1; }
	python3 -I /repo/rootfs/mkflows.py $U/flows.json start >/dev/null
	chroot $R chown -R nodered:nodered /var/lib/node-red

	echo "== check"
	for p in sbin/openrc usr/sbin/dropbear usr/sbin/sshd usr/sbin/i2cget usr/sbin/i2cset usr/bin/gpioget usr/bin/gpioset sbin/sfdisk \
		sbin/mkfs.ext4 sbin/mkfs.vfat usr/sbin/chronyd sbin/apk usr/bin/python3 usr/bin/node usr/bin/lsusb \
		usr/local/bin/c3hwd usr/local/share/c3hwd/irc-fw/irc-a.bin usr/local/share/c3hwd/irc-fw/irc-b.bin \
		usr/local/sbin/c3-update sbin/c3-init sbin/e2fsck usr/local/lib/node_modules/node-red/red.js \
		var/lib/node-red/node_modules/@flowfuse/node-red-dashboard/package.json \
		var/lib/node-red/node_modules/node-red-contrib-c3/c3.js \
		var/lib/node-red/flows.json var/lib/node-red/node_modules/node-red-contrib-c3/examples/DMPS3/Dashboard.json \
		"var/lib/node-red/node_modules/node-red-contrib-c3/examples/DMPS3/Front panel.json" \
		"var/lib/node-red/node_modules/node-red-contrib-c3/examples/DMPS3/Example - IR.json" \
		var/lib/node-red/node_modules/node-red-contrib-c3/examples/CP3N/Dashboard.json; do
		[ -e "$R/$p" ] || { echo "ERROR: no /$p in the root file system"; exit 1; }
	done
	rm -rf $R/var/cache/apk/* $R/root/.npm $R/tmp/*
	du -sk $R | sed "s/\t.*/ KiB unpacked/"
	tar --numeric-owner -C $R -cf /out/rootfs.tar .
	chown $OWNER /out/rootfs.tar /out/rootfs.manifest
'
echo "== rootfs.tar: $(stat -c %s "$OUT/rootfs.tar") bytes"
