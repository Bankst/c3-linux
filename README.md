# c3-linux

Mainline Linux for Crestron 3-Series units with the i.MX53 CPU module. The
supported units are the DMPS3-4K-100-C, the DMPS3-4K-150-C and the
CP3N. One SD card image serves all of them. It replaces the Crestron
firmware on the card with
mainline U-Boot, Linux 6.18 and Alpine Linux armv7. c3hwd, a hardware
daemon in Rust, talks to the I/O controllers of the unit. Node-RED with
Dashboard 2 and the c3 nodes is the control program.

Compatibility with Crestron programs, panels and tools is not a goal.

The U-Boot and kernel bases are the tsx-mainline i.MX53 forks, which also
carry the Crestron TSW-1050 and TSS-752 panels. These panels use the same
CPU. The DMPS3 and CP3N board files are patches in this repository.

This is a test release. Use it on a test unit only, and keep a backup of
the stock card ([docs/install.md](docs/install.md)).

## What works

| Part | DMPS3-4K-100-C | CP3N |
|---|---|---|
| Boot | U-Boot from the card. It finds the board and starts Linux. | Same |
| Ethernet | Rear LAN port, DHCP | Through the internal router module. c3-router opens its control link, so the router joins the LAN and forwards SSH and Node-RED to the CPU. |
| Front USB port | A USB network adapter (CDC NCM, the unit is 192.168.7.1) and a serial console, with the built-in drivers of Windows 10 and 11, macOS and Linux | Same |
| I/O controllers | The IN and OUT controllers on USB (c3hwd): routing, audio levels and mutes, presets, CEC send, input EDID, named signals | The I/O processor on USB (c3hwd): relays, versiports, IR, heartbeat |
| Front panel | Buttons, LEDs and the knob. A Node-RED template gives the stock behavior. | SW-R button, MSG LED, a status LED on the board |
| COM and IR | COM 1 and IR on the OUT controller | COM 1 to 3 (USB UARTs), IR on the I/O processor |
| Fans and temperatures | LM63 fan control in c3hwd, LM77 and LM63 sensors (read only in Node-RED) | DS3231 temperature |
| Clock | NTP | DS3231 RTC with a battery, NTP |
| Updates | Signed update bundles into the second system slot. The unit goes back to the old system if the new one does not start. The data stays. | Same |
| Node-RED | Dashboard pages for the system, AV, signals and the controllers | Dashboard pages for the system, COM and I/O |

The DMPS3-4K-150-C is a DMPS3-4K-100-C with two more inputs, DM 1 and
DM 2 (inputs 9 and 10). The DMPS3-4K-100-C column applies to it too.
The DM inputs have routing, the input signals and the input EDID, and
the templates use their front panel buttons and LEDs. Select its device
tree in `c3.txt` ([docs/models.md](docs/models.md#dmps3-4k-150-c)).

Other units with the same CPU module start with the code of their family
(DMPS3 or CP3). You can add the parts of your model to the code of its
family ([docs/models.md](docs/models.md)).

Not tested yet: this image on a DMPS3-4K-150-C (DM 1 and the DM buttons
were tested with an earlier image), DM 2 with a transmitter, Cresnet
devices, relays 2-8, the versiport outputs and analog inputs and the IR
outputs of the CP3N, the control subnet port of the CP3N, and the front
USB port with macOS, Linux and Windows 11 hosts.

## Documentation

- [docs/install.md](docs/install.md): back up the stock card, write the
  image, log in, set the MAC and use Node-RED.
- [docs/build.md](docs/build.md): build the image from source, the parts of
  the build and CI.
- [docs/update.md](docs/update.md): the card layout, the update bundles,
  the keys and the way back to the old system.
- [docs/models.md](docs/models.md): how the image finds the model, and how
  to add a model.
- [docs/signals.md](docs/signals.md): the named signals that flows use,
  with their type, values and access (made from the signal tables).
- [docs/hardware.md](docs/hardware.md): the tools on the unit to find
  out what a unit has: USB devices, joins, packets, MCU consoles, I2C,
  GPIO and LEDs, and what is safe.

## Repository

| Path | Content |
|---|---|
| `uboot/` | The U-Boot base (`UBOOT_REV`), the board patch and the build script |
| `kernel/` | The kernel base (`KERNEL_REV`), the device tree and config patches and the build script |
| `c3hwd/` | The hardware daemon (Rust) |
| `c3-update/` | The update tool (Rust): signed bundles, A/B slots |
| `irc-fw/` | An open firmware for the IR controller of the DMPS3 (optional, the first load needs an SWD probe) |
| `node-red-contrib-c3/` | The Node-RED nodes for c3hwd |
| `rootfs/` | The root file system: the services, the Node-RED versions, the flow templates and the signal table |
| `image/` | The card image |
| `ci/` | The build containers and the lint |
| `keys/` | The public key of the release update bundles |
| `tools/` | The source fetch, a build on another host, and the tool that makes docs/signals.md |

## License

GPL-2.0-or-later for the files of this project. The kernel and U-Boot
patches keep the licenses of Linux and U-Boot. See [LICENSE](LICENSE).

This project is not affiliated with Crestron Electronics. The repository
contains no Crestron files. The card image contains no Crestron software.
