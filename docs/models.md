# Models

The image supports the DMPS3-4K-100-C, the DMPS3-4K-150-C and the CP3N.
Other models of the same two families start with the code of their
family. You can then add the parts of your model, without a change to the
parts of the other models.

## Families and models

| Family | Default model | Other supported models | Other units with the same CPU module (not tested) |
|---|---|---|---|
| DMPS3 | DMPS3-4K-100-C | DMPS3-4K-150-C ([below](#dmps3-4k-150-c)) | DMPS3-4K-50, HD-MD8X1-4K, DM-MD8X1-4K-C |
| CP3 | CP3N | | CP3, and probably PRO3 and AV3 |

The boards of these units can be different from the default model.
U-Boot does the DMPS3 setup (the I/O expander, the PHYs, the Ethernet
switch, the fan PWM) on each unit with no device at I2C3 0x74. On a
board that is not a DMPS3, this setup can be wrong. Use a unit that you
can recover (keep a backup of the stock card).

The non-4K DMPS3 models and the DMPS3-4K-200, 300 and 400 have another
CPU (TI AM335x). The image does not start on them.

## DMPS3-4K-150-C

The DMPS3-4K-150-C is a DMPS3-4K-100-C with two more inputs, DM 1 and
DM 2, and their two front panel buttons. U-Boot cannot tell it from a
DMPS3-4K-100-C, so it starts the device tree of the DMPS3-4K-100-C. Set
the device tree of the model in `c3.txt` on the boot partition:

```
fdtfile=imx53-crestron-dmps3-4k-150-c.dtb
```

The system slots of this version have the file. A slot with an older
version does not have it, and U-Boot then stops at its prompt when it
goes back to that slot. So also copy the file to the top folder of the
boot partition, where U-Boot looks when the slot does not have it:

```
mount -o remount,rw /boot
cp /boot/a/imx53-crestron-dmps3-4k-150-c.dtb /boot/
sync
mount -o remount,ro /boot
```

(or from `/boot/b/`: use the slot that has the file).

Then `/run/c3-model` is `dmps3-4k-150-c`. With the device tree of the
DMPS3-4K-100-C, the unit works as a DMPS3-4K-100-C: the DM inputs have
no signals and the DM buttons do nothing.

This image did not run on a DMPS3-4K-150-C yet. The signals of DM 1 and
the DM buttons were tested on the unit with an earlier image. DM 2 was
never tested with a transmitter.

## How the image finds the model

1. U-Boot finds the family. A CP3 family base board has a device at
   I2C3 0x74 (U-Boot reads its BaseBoardId). A DMPS3 has no device there.
2. U-Boot starts the device tree of the default model of the family,
   from the folder of the slot (`a/` or `b/`) on the boot partition:
   `imx53-crestron-dmps3-4k-100-c.dtb` or `imx53-crestron-cp3n.dtb`.
3. U-Boot reads `c3.txt` on the boot partition. A line
   `fdtfile=<file>.dtb` starts another device tree.
4. The kernel command line gives Linux the family and the BaseBoardId
   (`c3.board`, `c3.base_board_id`).
5. Linux uses the `compatible` list of the device tree. The list goes
   from the model to its family. Each part of the image uses the first
   entry that it knows:

   ```
   compatible = "crestron,dmps3-4k-150-c", "crestron,dmps3-4k-100-c",
                "crestron,dmps3", "fsl,imx53";
   ```

| Part | What it gets from the list |
|---|---|
| `c3-board` | The family (`/run/c3-board`) and the model (`/run/c3-model`) |
| c3hwd | The family: which controllers it expects. The signal table: one layer for each entry |
| `c3-report` | When the image does not know the model or the BaseBoardId (`/run/c3-new`), a report on the boot partition |

## Work on a new model

The example is the DMPS3-4K-150-C, a DMPS3-4K-100-C with more parts. The
image has this model already, so the example shows what its files are. For
your model, use its name in place of `dmps3-4k-150-c`.

### 1. Start the image as it is

Write the image to the card of the unit and start it. U-Boot starts the
DMPS3-4K-100-C device tree. All the parts that the unit shares with the
DMPS3-4K-100-C work.

c3hwd logs each USB device that it does not use and that has no kernel
driver, and each Crestron device (USB vendor `14be`) that it does not
know. A model with more controllers shows them here:

```
grep 'USB device not in use' /var/log/c3hwd.log
c3hwd usb
```

`c3hwd usb` lists all USB devices and who uses them, and marks the
devices to look at with `new`.

### 2. Make a device tree for the model

Include the family file and add the parts of the model. Put the model
first in the compatible list, then the model that it extends, then the
family:

```
// SPDX-License-Identifier: GPL-2.0-or-later
/dts-v1/;
#include "imx53-crestron-dmps3.dtsi"

/ {
	model = "Crestron DMPS3-4K-150-C";
	compatible = "crestron,dmps3-4k-150-c", "crestron,dmps3-4k-100-c",
		     "crestron,dmps3", "fsl,imx53";
};
```

In this repository, add the file and its line in
`arch/arm/boot/dts/nxp/imx/Makefile` as a new patch in `kernel/patches/`,
and add the DTB name to `DTBS` in `kernel/build-kernel.sh`. The card
image then has the DTB on the boot partition.

### 3. Start the device tree of the model

Copy the DTB to the top folder of the boot partition (`C3BOOT`) and set
it in `c3.txt`. U-Boot looks in the folder of the slot (`a/` or `b/`)
first, then in the top folder:

```
fdtfile=imx53-crestron-dmps3-4k-150-c.dtb
```

At the next start:

- `c3-board` shows the model `dmps3-4k-150-c` in the family `dmps3`.
- c3hwd works as on a DMPS3-4K-100-C.
- The DMPS3 flow templates work.
- 60 s after the start, `c3-report` writes `c3-report-<model>.txt` to
  the boot partition. It does this only for a model that is not in
  `KNOWN_MODELS` yet (step 8). Add this report to an issue for the model.

### 4. Find the joins

The tools show the joins that the MCUs of the unit report, with the
signal name when the table has one. [hardware.md](hardware.md) has all
the tools to investigate a unit (also the packets, the MCU consoles,
I2C, GPIO and LEDs) and the risks.

- `c3hwd watch`: a live log, one line per event, in both directions
(`rx` from the MCUs, `tx` to the MCUs). Press a front panel button or
change an input, and read which join changed. A filter selects the
lines, for example `c3hwd watch --mcu in --id 0x14` (the front panel) or
`c3hwd watch --name 'input.*'`. c3hwd sends a join only when its value
changes. - `c3hwd joins`: asks the IN and OUT MCUs for their full state,
then lists every join, named or not. `c3hwd joins --unnamed` shows only
the joins that have no name. `c3hwd joins --unnamed --tsv` writes them
as rows of a signal table, with names to replace (`new.in_1_0d_a319`)
and the confidence `guess`. - The Joins page of the Dashboard templates
in Node-RED: the same live log (filter, pause) and the same list, with
the rows for a signal table.

`c3hwd watch` and `c3hwd joins` take the same filter: `--mcu`, `--id`,
`--join N` or `--join N-M`, `--kind` and `--name` (`*` matches any
text). Numbers are decimal or hex (`0x14`).

### 5. Add signals

Each entry of a compatible list can have a signal table:
`rootfs/joinmap-<entry>.tsv`. The family table of the DMPS3 is
`rootfs/joinmap-dmps3.tsv`. A table of the model adds rows to the family
table. A row with the name of a family row replaces it. A board gets only
the tables of the entries of its compatible list, so a CP3N has no DMPS3
signals. c3hwd loads these files in this order:

1. `/usr/local/share/c3hwd/joinmap.tsv` (rows for every board, if the
   file is there)
2. for each entry of the compatible list, from the family to the model:
   `/usr/local/share/c3hwd/joinmap-<entry>.tsv`, then
   `/etc/c3hwd/joinmap-<entry>.tsv`
3. `/etc/c3hwd/joinmap.tsv`

On the unit, put a table in `/etc/c3hwd/` and restart c3hwd
(`rc-service c3hwd restart`). In this repository, add
`rootfs/joinmap-<model>.tsv`. Each file has its own header line with the
columns of `rootfs/joinmap-dmps3.tsv`. The log shows the files that c3hwd
loaded.

The columns (tab-separated):

| Column | Content |
|---|---|
| `name` | The name of the signal, for example `out.analog.master_volume`. Flows use only this name. |
| `mcu`, `pipe`, `id` | Where the join is: `in` or `out`, the USB pipe, the Cresnet ID (`0x14`). |
| `kind` | `digital`, `analog`, `serial`, or `knob` (the knob packet of the DMPS3 front panel). |
| `join_ctl`, `join_fb` | The join that c3hwd writes and the join that the MCU reports. One of them can be empty. |
| `ctl_mode` | `value`, `level`, `pulse` (on, then off), or `pair:<on>/<off>` (true pulses one join, false the other). |
| `type` | `bool`, `bool_inv` (the wire is inverted), `uint`, `int` (signed 16-bit), `enum`, `text`, `bytes` (hex), `clicks`. |
| `unit`, `factor` | The value is the wire value times the factor, in the unit. A volume in 0.1 dB: unit `dB`, factor `0.1`. |
| `values` | For an enum: `wire=name,...`, for example `0=off,1=amber,2=green_blink,3=green`. |
| `min`, `max`, `idle` | The range and the value at rest, as wire values. c3hwd refuses a value out of range. |
| `confidence` | `live` (tested on a unit), `inferred`, `guess` or `code`. `{"cmd":"names"}` and the picker of `c3-signal` hide `guess` signals unless asked. |
| `note` | Free text. |
| `alias` | Old names of the signal, comma-separated. `get` and `set` take them, so a flow with an old name still works after a rename. `c3-signal` warns and uses the current name. |

`c3hwd joins --unnamed --tsv` writes rows in this form, with a name to
replace, the type from the kind and the confidence `guess`.

`docs/signals.md` lists all signals. `tools/mksignals.py docs/signals.md`
makes it from the tables. `ci/lint.sh` fails when it is not current.

#### Signal names

Flows use the names, so a name is an interface. Follow these rules:

- Lowercase words with `_`, joined with dots:
  `<area>.<thing>.<property>`, for example `out.analog.master_volume`.
- Numbered things get the number as a word of its own:
  `input.5.sync_detected`, not `input5_sync`.
- The areas of the DMPS3 family table: `switch`, `input`, `out`, `mic`,
  `scaler`, `sink`, `panel`, `device`. The areas of the CP3 family table
  (`rootfs/joinmap-cp3.tsv`): `relay`, `versiport`. A model adds to an
  area, or adds an area, and does not change the meaning of a name.
- The values of an enum are lowercase words with `_`: `hdmi_1`,
  `green_blink`.
- A published name does not change. If a name must change, put the old
  name into the column `alias` of the row. Remove an alias only at a new
  major version of the project.

### 6. Add flow templates

A new unit starts with one Node-RED tab, "Start here". The flow
templates are examples of `node-red-contrib-c3`: in the editor, Import >
Examples > node-red-contrib-c3. `rootfs/mkflows.py` makes them, and
`rootfs/mkrootfs.sh` puts them into the package, one folder for each
family. The code of each function node is a JavaScript file in
`rootfs/node-red/functions/`, with a comment at the top that tells what
it does. Edit the file, not the generated flow. `ci/lint.sh` checks the
syntax. Add a template for the model there. A model with no template can
use the templates of its family. An update brings the new templates and
does not change the flows of the unit.

### 7. Add code

c3hwd selects code by family (`board::is_dmps3()`, `board::is_cp3()`).
For code of one model, use `board::profiles()`: the entries of the list
without `crestron,`, from the model to the family.

### 8. Add the model to the image

When the model works:

- Add it to `KNOWN_MODELS` in `rootfs/overlay/etc/init.d/c3-board`.
- For a CP3 family model, add its BaseBoardId to `KNOWN_CP3_IDS` and to
  `board_late_init` in the U-Boot board patch.
- If U-Boot can find the model by itself (for example by a strap or an
  ID), set its `fdtfile` in `board_late_init`. Then the model needs no
  `c3.txt`.
- Add the model to the table in [README.md](../README.md).
