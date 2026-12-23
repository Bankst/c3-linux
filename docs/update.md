# Update

A unit updates itself from an update bundle (`<version>.c3up`). The card
has two system slots. An update goes into the slot that does not run. If
the new system does not start, or does not become healthy, the unit goes
back to the old system by itself. The data of the unit stays.

## The card

| Part | Content |
|---|---|
| Raw area | U-Boot, the EBOOT configuration block (the MAC), the slot state (LBA 0x800), the U-Boot report |
| p1 `C3BOOT` (FAT) | `a/` and `b/`: the kernel, the DTBs and the version of each slot. `c3.txt`. |
| p2 | The root file system of slot a (1 GiB) |
| p3 | The root file system of slot b (1 GiB) |
| p4 `c3data` | The data of the unit |

The root file system of a slot is read-only. At each start, `c3-init`
mounts p4 on `/data` and puts overlays on `/etc`, `/var/lib` and `/root`.
Your changes in these folders go to p4 and stay after an update. For
example: the flows, the Node-RED settings, the c3hwd settings, the
passwords, the SSH keys, the host name, the MAC and the network settings.
The logs (`/var/log`) are also on p4. `/tmp`, `/var/tmp` and `/var/cache`
are in RAM.

The packages and the programs come with the system. `apk add` fails on
the read-only root. Build an image with the package instead
([build.md](build.md)).

## Power cuts and card wear

Units of this kind often lose the power with no shutdown. The image is
made for that:

- The root file system of a slot is read-only: a power cut cannot damage
  it.
- The boot partition (`/boot`, FAT, no journal) is read-only too.
  `c3-update` and `c3-report` mount it read-write only for a short write
  (some seconds) and read-only again. At each start, the fsck service
  checks it and repairs it.
- The data partition (ext4) has a journal. `c3-init` checks and repairs
  it at each start, before it mounts it. Programs save their files with
  a temporary file and a rename (c3hwd settings) or with a backup file
  (Node-RED flows), so a power cut leaves the old file or the new one.
- `/tmp`, `/var/tmp` and `/var/cache` are in RAM. There is no swap, and
  no access times are written (`noatime`).
- The logs are the only regular writes, a few KB per hour. Each log of a
  service stays below 1 MiB (`c3-logtrim`, every 15 minutes, keeps one
  older file `<log>.1`). Syslog (`messages`) has its own limit. The
  packet trace of c3hwd writes much more: it is off at each start.

A power cut during `c3-update install` leaves the target slot with no
system. The running slot stays the good slot. Install the bundle again.

## Install an update

Copy the bundle to the unit and install it:

```
scp c3-linux-20261219-0430.c3up root@<address>:/tmp/
ssh root@<address> c3-update install /tmp/c3-linux-20261219-0430.c3up
ssh root@<address> reboot
```

Or in one step, with no copy on the unit:

```
ssh root@<address> c3-update install --reboot - < c3-linux-20261219-0430.c3up
```

`c3-update install`:

1. Checks the signature of the bundle with the trusted keys
   (`/etc/c3-update/keys/*.pub`).
2. Writes the system into the other slot and checks the SHA-256 of each
   file. It reads the root file system back from the card.
3. Marks the slot to try at the next start.

`c3-update verify <bundle>` does step 1 and all the checks of step 2,
with no write.

## After the reboot

1. U-Boot starts the new slot and counts the start.
2. After the start, `c3-confirm` waits until c3hwd and Node-RED answer (a
   service that you disabled is not checked). Then it makes the new slot
   the good slot.
3. If they do not answer in 5 minutes, the unit reboots. After 3 starts
   with no confirm, U-Boot starts the old slot again.

The log is `/var/log/c3-update.log`. `c3-update status` shows the running
slot, the good slot, a slot on try and the version in each slot:

```
running: slot b (c3-linux-20261219-0430)
state:   good slot b
slot a:  c3-linux-20261212-0915 (/dev/mmcblk0p2)
slot b:  c3-linux-20261219-0430 (/dev/mmcblk0p3)
keys:    c3-own.pub
```

To keep a slot on try without the health check, run
`c3-update mark-good`. To start the other slot once by hand, set
`c3_boot_slot=a` (or `b`) in `c3.txt` (see [install.md](install.md),
"Boot settings": `/boot` is read-only on a running unit).

On a DMPS3, c3hwd saves the last output volumes, program levels and mutes.
A c3hwd from before this function does not update them, and removes them
when it saves a setting. After a return from such a slot, check the output
volumes and mutes: they can be old, or have the start values.

## Keys

A unit accepts only bundles with a signature of a key in
`/etc/c3-update/keys/`. The image gets its keys at the build:

- `build.sh --sign <key>` signs the bundle with `<key>.key` and puts
  `<key>.pub` into the image.
- `build.sh --trust <file.pub>` adds more keys.

A release image trusts the release key of the project
(`keys/release.pub`), so it takes the bundles of the releases. An image
with no key accepts no bundle. To make a key pair (no password, so that
a build can use it):

```
minisign -G -W -p my.pub -s my.key
```

Keep `my.key` secret. To trust a key on a unit that already runs, copy
the `.pub` file to `/etc/c3-update/keys/` (it stays after an update).

## What an update does not change

- U-Boot. Write a new U-Boot only when its release notes tell you to.
  An error in U-Boot can stop the unit, and then you must write the card
  on a PC.
- The card layout. A card with the layout of an older image (one root
  partition, no slots) cannot take bundles. Write the full card image
  once ([install.md](install.md)). This erases the data of the unit.
