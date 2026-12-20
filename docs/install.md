# Install

The card image replaces the Crestron firmware on the SD card of a
DMPS3-4K-100-C, a DMPS3-4K-150-C or a CP3N. The same image serves all of
them.

## Back up the stock card

The stock card holds the Crestron OS and the configuration of the unit.
The image replaces all of it. Without a backup you cannot go back.

1. Remove the power from the unit.
2. Remove the microSD card.
3. Make a full copy of the card on a PC. On Linux, where `/dev/sdX` is the
   card:

   ```
   sudo dd if=/dev/sdX of=stock-card.img bs=4M status=progress
   ```

4. Keep `stock-card.img` in a safe location.

To go back to the stock firmware, write `stock-card.img` to the card.

## Write the image

The image is `c3-linux-<version>.img.zst` (zstd). Unpacked, it is
3980394496 bytes and fits the 4 GB card of the unit. The card gets two
system slots and a data partition ([update.md](update.md)). Later
versions install as update bundles, and the data of the unit stays.
Write the full image only for the first installation, or to start again
with no data: it erases the data of the unit.

On Linux:

```
zstdcat c3-linux-<date>.img.zst | sudo dd of=/dev/sdX bs=4M conv=fsync status=progress
```

On Windows, unpack the file with 7-Zip (with zstd support) or `zstd.exe`.
Then write the `.img` file with balenaEtcher or Rufus.

Put the card back in the unit and apply the power. U-Boot finds the board
and starts Linux. The first start takes about 1 minute. Node-RED is ready
about 40 s after Linux. On the DMPS3, the PWR LED blinks while the unit
starts and stays on when Node-RED runs. On the CP3N, the front PWR LED
shows only the supply. A green LED on the board, inside the case, blinks
in its place.

## Log in

An image from a release is a public image:

- User: `root`
- Password: `root`

Change the password after the first login (`passwd`). An image that you
build with `--keys` has no password. Root logs in with your SSH key only.

You can log in through:

- SSH on the LAN: `ssh root@<address>` on port 22 (Dropbear) or port 2222
  (OpenSSH).
- The front USB device port. The unit is a USB network adapter (CDC NCM)
  and a USB serial port (CDC ACM). Windows 10 and 11, macOS and Linux
  use their built-in drivers. The unit is 192.168.7.1 and gives the PC
  192.168.7.2. Use `ssh root@192.168.7.1`, or the serial port at
  115200 baud.
- The serial console of the CPU module (UART1, 115200 baud).

To find the address, look in the DHCP leases of your router. The host
name is `dmps3` or `cp3n`.

## Boot settings

The boot partition (`C3BOOT`) has the file `c3.txt`. U-Boot reads it
before it starts Linux. As shipped, it changes nothing. It can start
another device tree (`fdtfile=`) or add kernel arguments
(`c3_extra_bootargs=`). The comments in the file tell how. A model that
the image does not support yet uses it: see [models.md](models.md). A
DMPS3-4K-150-C uses it to select its own device tree.

On a running unit the boot partition is `/boot`, read-only (so that a
power cut cannot damage it). To edit `c3.txt` there:

```
mount -o remount,rw /boot
vi /boot/c3.txt
mount -o remount,ro /boot
```

Or edit it on a PC, with the card in a card reader.

## Set the MAC address

A public image holds no MAC address.

DMPS3: at the first start the unit makes a random MAC and keeps it in
`/etc/c3-mac`. Set the real MAC of the unit (it is on the label of the
unit):

```
c3-mac                          # show the MAC
c3-mac set 00:10:7f:aa:bb:cc    # save the MAC
reboot
```

After the reboot the unit gets a new DHCP address.

CP3N: the CPU is behind the internal router module. Only the CPU MAC that
the router knows gets the internal address that the port forwards use.
c3-router reads this MAC from the router, sets it and connects again. You
do not have to do anything. If you have no access on the LAN after
3 minutes, log in on the front USB port and read
`/var/log/c3-router.log`.

An image for your own unit can hold its MAC: give `build.sh` the
`--unit` option with the EBOOT configuration block of the stock card
([build.md](build.md)).

## Update

See [update.md](update.md): `c3-update install <bundle>`, then reboot.
The unit goes back to the old system by itself if the new one does not
start.

## Use Node-RED

- Editor: `http://<address>:1880`
- Dashboard: `http://<address>:1880/dashboard`

The editor and the dashboard have no password. Use the unit only on a
network that you trust.

A new unit has one tab, "Start here". The flows are yours. To add a
ready-made flow, open the menu, then Import > Examples >
node-red-contrib-c3, and click Deploy:

| Template | Content |
|---|---|
| DMPS3 > Dashboard | The dashboard: temperatures, routing, audio, signals, MCUs, joins |
| DMPS3 > Front panel | The front panel behavior of the stock firmware: the input buttons route, the LEDs show sync and route, the knob sets the volume |
| DMPS3 > Example - IR | Small parts to read and change: send IR codes, show the keys of a remote, use them for the volume and the source, learn a key |
| CP3N > Dashboard | The dashboard: unit state, COM ports, relays, versiports, joins, signals |
| CP3N > Example - inputs and relays | A small flow by signal names to read and change: relay 1 follows I/O 1, an inject node pulses relay 2, I/O 2 switches relay 3 |

c3hwd has no front panel logic. With no flow for the DMPS3 front panel,
the buttons and the knob do nothing. c3hwd controls the fans. Node-RED
gets the temperatures and the fan speed, but cannot set the fans. An
update brings new templates and does not change your flows.

## Logs

| File | Content |
|---|---|
| `/var/log/c3hwd.log` | The hardware daemon |
| `/var/log/node-red.log` | Node-RED |
| `/var/log/c3-router.log` | The router link (CP3N) |
| `/var/log/c3-update.log` | The confirm of a slot after an update |
