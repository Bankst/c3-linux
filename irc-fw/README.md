# IR controller firmware

An open replacement for the firmware of the IR controller (IRC) of the
DMPS3-4K-100-C: an STM32F103 on I2C1 of the OUT MCU (7-bit address 0x2D,
0x5A on the wire). The stock firmware decodes only standard RC5 on the
front IR window. This firmware keeps the stock interface and adds:

- a decoder for NEC (also extended and repeat), Samsung32, JVC,
  Panasonic (Kaseikyo 48), Sharp, Sony SIRC 12/15/20, RC5 (also
  extended) and RC6 mode 0,
- a raw mode that sends the times of each received frame to Linux, so
  that c3hwd can learn an unknown remote as a Pronto code,
- a command channel from Linux through the stock OUT firmware,
- updates from Linux after the first load by SWD: two app slots, a CRC
  check, and a fall back to the old image when a new one does not start.

**Status: runs on one DMPS3.** Tested there: the first load by SWD, all
receive formats and the IR output (IR OUT in front of the IR window),
update, rollback, a restart of the unit, and the way back with `IRPROG`
(the flash is then equal to the backup). Not tested: real remotes and
1-way serial.
The images are in the c3-linux system, but nothing installs them by
itself. Without this firmware the unit keeps the stock one (RC5 only).

## Files

| Path | What |
|---|---|
| `src/irdecode.c` | Frame decoders (plain C) |
| `src/link.c` | The packet link to the OUT: one packet per I2C write, attention pulse and two reads |
| `src/proto.c` | The packets of the OUT: identify, enter loader, play, stop, serial, c3 commands |
| `src/irtx.c` | Play and 1-way serial packets as mark/space steps, and the step sequence |
| `src/irkeys.c` | Key reports: new key, held key every 480 ms, release after 150 ms, raw frames |
| `src/slots.c` | The two app slots, the slot choice at start and the update |
| `src/main.c` | The hardware: clocks, pins, I2C1 slave, TIM3/TIM2 transmit, TIM4 receive, window watchdog |
| `src/flash.c` | Flash erase and write (only the slot area) |
| `src/stage.c`, `src/stage.ld` | The start stage at 0x08003800, with the stock app header |
| `src/startup.c`, `src/app.ld` | Vector table, image header and memory layout of the app |
| `src/layout.h` | The flash layout |
| `tools/mkimage.py` | Writes the length and CRC into an image, makes the SWD file |
| `test/` | Host tests: 87 decoder frames (with receiver distortion and jitter), link, packets, transmit, serial, keys, slots and updates on a simulated flash (also a power cut at each flash operation) |

`irc-fw/build.sh <work-dir> <out-dir>` runs the tests and the build in a
container (`build.sh` of the repository uses it). Without a container:
`make test` and `make fw`, with gcc, python3 and arm-none-eabi-gcc.
`make fw` gives:

| File | What |
|---|---|
| `out/irc-swd.bin` | The first load by SWD at 0x08003800: the stage, slot A with its state, an empty slot B |
| `out/irc-a.bin`, `out/irc-b.bin` | The app for slot A and for slot B, for updates from Linux |
| `out/stage.bin` | The stage alone (in irc-swd.bin) |

## Flash layout

| Address | Size | What |
|---|---|---|
| 0x08000000 | 14 KiB | Stock loader. Never written |
| 0x08003800 | 2 KiB | Start stage. The stock loader starts it. Written only by SWD |
| 0x08004000 | 48 KiB | Slot A: app image, state in the last page |
| 0x08010000 | 48 KiB | Slot B: app image, state in the last page |
| 0x0801C000 | 15 KiB | Free |
| 0x0801FC00 | 1 KiB | Settings page of the stock firmware. Never written |

The stage starts the bootable slot with the highest sequence number. A
slot is bootable when its image has a good CRC, the update of it was
complete, and the image is confirmed or has a try left. A new image is
confirmed by its first packet from the OUT. Until then it runs with the
window watchdog (about 58 ms), it resets itself when no packet comes
within 1 s, and each start uses one of 3 tries. So a new image that
faults, hangs or does not talk to the OUT falls back to the old image
after 3 starts. A rollback goes only to a confirmed image. With no bootable slot, the stage enters the
stock loader, so the OUT can upload the stock image.

On the unit:

```
c3hwd irc                # the version, the slots and the images of this system
c3hwd irc update         # write the images of this system
c3hwd irc rollback       # back to the image in the other slot
c3hwd irc reset          # restart the IR controller
```

A new c3-linux system can bring new images. Run `c3hwd irc update` to
install them. Send no IR codes during an update.

The update (c3hwd `{"cmd":"irc","op":"update"}`, see `c3hwd/src/ircfw.rs`):

1. c3hwd asks for the slot status and takes the image of the slot that
   does not run (irc-a.bin or irc-b.bin).
2. Begin: the firmware erases the state page of that slot.
3. The image in parts of 128 bytes (option `chunk`, up to 250), each with
   a reply. Each page is erased when the first part for it comes.
4. End: the firmware checks the image (header, CRC) and writes the next
   sequence number.
5. Reset. The stage starts the new image. The status request of c3hwd is
   its first packet and confirms it.

A power cut at any time leaves the old image bootable (host test). The
CPU stops while the flash is busy, so the firmware does not start an
update while a code plays, and it sends no key reports during it.

## Interface (kept from the stock firmware)

From a static analysis of the stock IRC and OUT firmware (the notes are
not in this repository).

- App at 0x08003800, vector table of 59 entries, the 36-byte app header
  at 0x080038EC. The loader (0x08000000-0x080037FF) stays as it is.
- Before the loader starts the app, it checks the app header: the prefix
  starts with "IR", and the CRC-16/XMODEM of a range is the 16-bit word
  at an address, both given in the header. The stage header gives the
  stage itself, and `mkimage.py swd` writes the CRC into its last 2
  bytes. `mkimage.py check` does the same check on a file.
- The loader starts the app with BASEPRI 0xF0 and VTOR on the loader. The
  stage and the app set both again.
- The loader reads its mode from the word at RAM 0x20000000 ("UPG\0" =
  wait for an upload, and others) after each reset, also a watchdog or
  NRST reset. The links leave 0x20000000-0x2000000F free.
- Ready packet `02 03 18 07 09` after the start, identify reply
  `02 1F 05 00 00 "IRController [v1.2456.00042]"`. With any other
  version, the OUT reloads the stock image at its next start.
- `F0 02 04 04` enters the loader as the stock firmware does ("UPG\0" and
  0xF0 at RAM 0x20000000, window watchdog reset), so `IRPROG` on the OUT
  console still restores the stock image.
- Type 0x16: play (sub 0), stop (sub 1), 1-way serial (sub 3).
- Key reports type 0x09: `78 AA CC` for standard RC5 (as stock, so c3hwd
  without changes still works), `00 00 00` for the release.

## New: reports and commands

| Packet | Direction | Meaning |
|---|---|---|
| `79 PP FL NB A1 A0 C1 C0 V...` | to Linux | Key of any protocol: protocol, flags (bit 0 repeat, bit 1 toggle), data bits, address, command, data bits in send order |
| `7A SQ PT FL t1 t0 ...` | to Linux | Raw mode: the mark/space times of one frame in us, in parts of 17 times. FL bit 0 = last part |
| `7F SUB ...` | to Linux | Reply to a c3 command |
| `xx LL 16 C3 11` | from Linux | Info: reply `7F 11 "c3-linux irc 0.3"` |
| `xx LL 16 C3 12 P` | from Linux | Gate level of a mark: 0 high (default), 1 low |
| `xx LL 16 C3 13 R` | from Linux | Raw mode off/on |
| `xx LL 16 C3 14 E` | from Linux | Key reports off/on |
| `xx LL 16 C3 15 BASE LEN CRC` | from Linux | Update begin (32-bit little endian each). Reply `7F 15 ST` |
| `xx LL 16 C3 16 OFF DATA...` | from Linux | Update part (16-bit offset). Reply `7F 16 ST NEXT`, with the next offset |
| `xx LL 16 C3 17` | from Linux | Update end: check and commit. Reply `7F 17 ST` |
| `xx LL 16 C3 18` | from Linux | Reset after the reply |
| `xx LL 16 C3 19` | from Linux | Rollback: the other slot starts after a reset. Reply `7F 19 ST` |
| `xx LL 16 C3 1A` | from Linux | Slot status: `7F 1A RUN` and for each slot flags, sequence (16 bit), tries |

The OUT forwards type 0x16 from Linux to the IRC unchanged, and type 0x09
from the IRC to Linux with its full length (both code-proven in the OUT
firmware). The stock IRC firmware ignores subs above 4, so a c3 command
with no reply means that the stock firmware runs. c3hwd: `{"cmd":"irc",
"op":"info"|"mark_low"|"raw"|"reports","value":bool}`, `"op":"status"|
"reset"|"rollback"`, `"op":"update","dir":DIR`, events `irc`,
`ir_learn` (with a Pronto code at 38 kHz). ST is 0 for good, else
`UPD_*` in `src/slots.h`.

## Differences from the stock firmware

- The gate timer TIM2 counts TIM3 updates through the internal trigger
  ITR2. The stock firmware counts the carrier on pin PA0, which needs a
  wire from PA6 on the board (not proven). PA0 stays an input.
- The gate (PA1) is a GPIO set by the TIM2 update interrupt, not the
  timer output. Its level in a mark is a setting (command 12), because
  the stock level was not proven. The default (high in a mark, low when
  idle) follows the stock idle level.
- The receiver measures in 1 us steps with 16-bit wrap handled. The stock
  decoder lost about 1 frame in 10 at the timer wrap.
- No RTOS, no IRC console, no settings page, no factory test.
- No independent watchdog. If a software-started IWDG ran on after a
  reset, it would break the upload of the stock image by the loader
  (IRPROG). A new image uses the window watchdog until it is confirmed:
  a reset stops the window watchdog.

## Loading it (SWD), and the way back

Linux cannot do the first load: the OUT uploads only its own embedded
stock image (IRPROG, or at its start when the version reply is wrong).
After the first load, updates come from Linux (see above). The first load
needs an SWD probe (for example an ST-Link or a CMSIS-DAP probe) on the
IRC (U13, STM32F103CB). The DMPS3 has a 2x5 JTAG header for it, next to
U13. The pitch is 1.27 mm, so jumper wires need a 2x5 1.27 mm breakout
board. Odd pins are in one row:

| Pin | Signal | Pin | Signal |
|---|---|---|---|
| 1 | GND | 2 | SWCLK (PA14) |
| 3 | 3.3 V (probe VTref) | 4 | PB3 (TDO, SWO) |
| 5 | PB4 (NJTRST) | 6 | SWDIO (PA13) |
| 7 | not known | 8 | NRST |
| 9 | GND | 10 | PA15 (TDI) |

![An Adafruit SWD breakout on the header next to U13](img/swd-connection.jpg)

The photo shows an Adafruit SWD 1.27 mm breakout with four wires:

| Wire | Signal | Header pin |
|---|---|---|
| green | GND | 1 or 9 |
| orange | SWCLK | 2 |
| yellow | SWDIO | 6 |
| blue | NRST | 8 |

**Do not follow the names on such a board.** They are for the standard
ARM pinout, and this header is different. Go by the pin positions in the
table, and check pins 1 and 9 for GND with a meter first.

Do not connect the 3.3 V output of the probe. For a CMSIS-DAP probe, use
`-f interface/cmsis-dap.cfg -c "transport select swd"` in place of
`-f interface/stlink.cfg` below.

Rules:

1. Never change the option bytes and never remove the read protection.
   Removing it erases the whole flash, also the loader. Without the
   loader, the OUT can no longer restore the stock image.
2. Back up the whole flash first.
3. Run `python3 tools/mkimage.py check BACKUP 0x08000000` on the backup:
   the stock app must pass. A loader that fails this check is not the
   loader this firmware was made for: stop.
4. Erase and write only 0x08003800-0x0801FBFF. Keep the loader and the
   last page.

With OpenOCD (the unit on, the probe connected):

```
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; stm32f1x options_read 0; exit"
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; dump_image irc-backup.bin 0x08000000 0x20000; exit"
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; flash erase_address 0x08003800 0x1C400; \
      flash write_image out/irc-swd.bin 0x08003800 bin; \
      verify_image out/irc-swd.bin 0x08003800 bin; reset run; exit"
```

If `options_read` shows read protection, stop: do not continue.

After a session, the core must run with debug off: a halted IRC does
not answer the OUT. A reset of the IRC can halt it at the reset vector
while debug is on. Check DHCSR (0xE000EDF0) and write 0xA05F0000 to it.

The way back to the stock firmware, without the probe:
`c3hwd console out IRPROG`, or a restart of the unit if the new firmware
does not answer the version request. The loader then erases
0x08003800-0x0801FBFF (the stage, both slots and their state pages) and
writes the stock image. To use this firmware again, load it by SWD again.
With the probe: write the backup.

## Test plan on the unit

1. Restart the DMPS3. `{"cmd":"irc","op":"info"}` must give the event
   `irc` with the text "c3-linux irc 0.3". No reply: the stock firmware
   runs (the OUT may have reloaded it).
2. `{"cmd":"irc","op":"reset"}`, then `info` again: the IRC must come
   back. This tests that the stock loader starts the stage after a plain
   reset (no "UPG" marker). The updates and the fall back need this.
3. RC5 loop test with an emitter on IR OUT in front of the IR window:
   the codes must come back. If nothing comes back,
   send `{"cmd":"irc","op":"mark_low","value":true}` and test again.
4. NEC from the emitter (for example `nec:11EE18E7`): an `ir_in` event
   with `"protocol":"nec"`, address 0x88, command 0x18. Then Sony,
   Samsung and RC6 from a remote.
5. Raw mode: `{"cmd":"irc","op":"raw","value":true}`, press a key of any
   remote: an `ir_learn` event with a Pronto code. Send it back with
   `ir_send` and check the device.
6. 1-way serial on the IR port (`ir_serial`), with a scope or a
   TTL-serial adapter.
7. Update: copy out/irc-a.bin and out/irc-b.bin to a directory on the
   unit, `{"cmd":"irc","op":"update","dir":DIR}`. The reply must give
   slot b, confirmed. Then `status`, `rollback` (slot a must run again
   after it) and an update again.
8. A restart of the unit and `IRRESET` on the OUT console: the confirmed
   slot must start, with no reload of the stock image.
9. `IRPROG` on the OUT console: the stock firmware must come back.

## Not known yet (test with a scope or on the unit)

- The gate level in a mark (setting 12 exists for this).
- How PA1, PA2, PA6 and PB10 combine at the IR OUT jack.
- The time from reset to the ready packet (the OUT waits 2 s).
- The longest type 0x16 packet that the OUT forwards. The update uses
  parts of 128 bytes (option `chunk`).
- Whether the OUT minds the stretched I2C clock while the flash is busy
  (up to 40 ms for a page erase). c3hwd sends nothing else during an
  update, and the OUT sends nothing to the IRC on its own.
