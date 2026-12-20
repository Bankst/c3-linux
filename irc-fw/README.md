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
- a command channel from Linux through the stock OUT firmware.

**Status: built and tested on the host only. It has not run on a unit.**

## Files

| Path | What |
|---|---|
| `src/irdecode.c` | Frame decoders (plain C) |
| `src/link.c` | The packet link to the OUT: one packet per I2C write, attention pulse and two reads |
| `src/proto.c` | The packets of the OUT: identify, enter loader, play, stop, serial, c3 commands |
| `src/irtx.c` | Play and 1-way serial packets as mark/space steps, and the step sequence |
| `src/irkeys.c` | Key reports: new key, held key every 480 ms, release after 150 ms, raw frames |
| `src/main.c` | The hardware: clocks, pins, I2C1 slave, TIM3/TIM2 transmit, TIM4 receive |
| `src/startup.c`, `src/link.ld` | Vector table, app header, memory layout |
| `test/` | Host tests: 87 decoder frames (with receiver distortion and jitter), link, packets, transmit, serial, keys |

Build on the build host: `make test` and `make fw` (out/irc.bin, linked
at 0x08003800). It needs gcc and arm-none-eabi-gcc.

## Interface (kept from the stock firmware)

From a static analysis of the stock IRC and OUT firmware (the notes are
not in this repository).

- App at 0x08003800, vector table of 59 entries, the 36-byte app header
  of the stock image at 0x080038EC. The loader (0x08000000-0x080037FF)
  stays as it is.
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
| `xx LL 16 C3 11` | from Linux | Info: reply `7F 11 "c3-linux irc 0.1"` |
| `xx LL 16 C3 12 P` | from Linux | Gate level of a mark: 0 high (default), 1 low |
| `xx LL 16 C3 13 R` | from Linux | Raw mode off/on |
| `xx LL 16 C3 14 E` | from Linux | Key reports off/on |

The OUT forwards type 0x16 from Linux to the IRC unchanged, and type 0x09
from the IRC to Linux with its full length (both code-proven in the OUT
firmware). The stock IRC firmware ignores subs above 4, so a c3 command
with no reply means that the stock firmware runs. c3hwd: `{"cmd":"irc",
"op":"info"|"mark_low"|"raw"|"reports","value":bool}`, events `irc`,
`ir_learn` (with a Pronto code at 38 kHz).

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
- No independent watchdog for the main loop. If a software-started IWDG
  ran on after a reset, it would break the upload of the stock image by
  the loader (IRPROG). Check this on a unit before adding one.

## Loading it (SWD), and the way back

Linux cannot load it: the OUT uploads only its own embedded stock image
(IRPROG, or at its start when the version reply is wrong). Loading needs
an SWD probe (for example an ST-Link) on the IRC: SWDIO = PA13, SWCLK =
PA14, GND, 3.3 V reference, and NRST if available. The pads on the board
are not known yet.

Rules:

1. Never change the option bytes and never remove the read protection.
   Removing it erases the whole flash, also the loader. Without the
   loader, the OUT can no longer restore the stock image.
2. Back up the whole flash first.
3. Erase and write only 0x08003800-0x0801FBFF. Keep the loader and the
   last page.

With OpenOCD (the unit on, the probe connected):

```
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; stm32f1x options_read 0; exit"
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; dump_image irc-backup.bin 0x08000000 0x20000; exit"
openocd -f interface/stlink.cfg -f target/stm32f1x.cfg \
  -c "init; reset halt; flash erase_address 0x08003800 0x1C400; \
      flash write_image out/irc.bin 0x08003800 bin; \
      verify_image out/irc.bin 0x08003800 bin; reset run; exit"
```

If `options_read` shows read protection, stop: do not continue.

The way back to the stock firmware, without the probe:
`c3hwd console out IRPROG`, or a restart of the unit if the new firmware
does not answer the version request. With the probe: write the backup.

## Test plan on the unit

1. Restart the DMPS3. `{"cmd":"irc","op":"info"}` must give the event
   `irc` with the text "c3-linux irc 0.1". No reply: the stock firmware
   runs (the OUT may have reloaded it).
2. RC5 loop test with an emitter on IR OUT in front of the IR window:
   the codes must come back. If nothing comes back,
   send `{"cmd":"irc","op":"mark_low","value":true}` and test again.
3. NEC from the emitter (for example `nec:11EE18E7`): an `ir_in` event
   with `"protocol":"nec"`, address 0x88, command 0x18. Then Sony,
   Samsung and RC6 from a remote.
4. Raw mode: `{"cmd":"irc","op":"raw","value":true}`, press a key of any
   remote: an `ir_learn` event with a Pronto code. Send it back with
   `ir_send` and check the device.
5. 1-way serial on the IR port (`ir_serial`), with a scope or a
   TTL-serial adapter.
6. `IRPROG` on the OUT console: the stock firmware must come back.

## Not known yet (test with a scope or on the unit)

- The gate level in a mark (setting 12 exists for this).
- How PA1, PA2, PA6 and PB10 combine at the IR OUT terminal.
- Whether the loader checks the app (header, checksum) before it starts
  it. If it does not start this app, the IRC does not answer, and the
  OUT reloads the stock image at its next start.
- The time from reset to the ready packet (the OUT waits 2 s).
