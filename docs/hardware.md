# Investigate the hardware

The tools on the unit to find out what a unit has and what its parts do:
the model, the USB devices, the joins of the MCUs, the packets, the MCU
consoles, the I2C devices, the GPIO lines and the LEDs. Use them when the
image does not know your model, or when a part of your unit does not
work yet. Then put what you found into a signal table or a device tree
([models.md](models.md)).

Log in with SSH ([install.md](install.md)). The commands are for root.

## Before you start

Most steps only read. The steps that write can stop a part of the unit
until the next start, and some can damage the hardware:

- **GPIO lines.** A line can hold a reset or an enable of another part.
  On the DMPS3-4K-100-C, the line PROC_INIT_DONE (GPIO3_31) low turned
  the PWR LED amber, but it also stopped the Ethernet switch until a
  reboot. Drive only lines that you know. Never drive a line that a
  driver uses (`gpioinfo` shows its consumer, for example
  `consumer="pwr"`).
- **I2C writes.** The PMIC (DA9053) sets the supply voltages. A wrong
  write can stop the unit or damage it. Do not write to an address that
  `i2cdetect` shows as `UU` (a driver uses it), and do not write to a
  device that you do not know.
- **MCU consoles.** Some console commands change the configuration or
  the firmware of an MCU. Read the help of the MCU first (`HELP`) and use
  only commands that read.

Make a backup of the card first ([install.md](install.md)). If a part
stops, reboot the unit (`reboot`) or remove the power for 10 s. The image
has no `devmem` and no tool that writes the CPU registers. That is on
purpose: a wrong write there can hang the unit.

## 1. The model

```
cat /proc/device-tree/model
tr '\0' '\n' < /proc/device-tree/compatible
cat /run/c3-board /run/c3-model
```

If the image does not know the model, the service `c3-report` writes a
report to the boot partition 60 s after the start:
`/boot/c3-report-<model>.txt`. It has the board, the USB devices, the I2C
devices, the GPIO state and the log of U-Boot. Add it to an issue for
the model.

## 2. The USB devices

```
c3hwd usb
lsusb -t
```

`c3hwd usb` shows each device and what uses it: c3hwd, a kernel driver,
or nothing. A Crestron device that c3hwd does not know is marked `new`.
The c3hwd log (`/var/log/c3hwd.log`) also names each device that nothing
uses.

## 3. The named signals and the joins

The named signals of the board, with the type, the values or the range,
the access, the current value and the note:

```
c3hwd signals                     # all signals of this board
c3hwd signals 'versiport.4.*'     # the signals of I/O 4 (CP3N)
c3hwd signals --all               # also the signals marked as a guess
```

The Signals page of the Dashboard templates shows the same.
[signals.md](signals.md) lists the signals of all boards.

The MCUs of the DMPS3 report their state as joins (digital, analog and
serial values on numbered places). c3hwd gives names to the joins that
the signal table knows ([signals.md](signals.md)).

```
c3hwd joins             # every join, with the name if it has one
c3hwd joins --unnamed   # only the joins with no name
c3hwd joins --unnamed --tsv > /etc/c3hwd/joinmap-new.tsv
```

`c3hwd joins` first asks the IN and OUT MCUs for their full state. It
lists the joins that the MCUs reported (`rx`) and the joins that c3hwd
sent (`tx`, with the last value sent): on the CP3N, the I/O processor
reports only the versiport inputs, and the relays show only as sent
joins. With `--tsv`, the unnamed joins come out as rows of a signal
table, with a name to replace and the confidence `guess`. The Joins page
of the Dashboard templates in Node-RED shows the same list.

The tools see only what an MCU reports, and what a client sends. They
cannot find a join that is an output only (a relay, a LED, a mode): the
MCU accepts it and says nothing. The names of such joins come from the
firmware of the MCU, from the drivers of the stock system, or from the
traffic of the stock system. To try a join that you found there, send it
with `c3-join-out` or `{"cmd":"digital"}` (raw), and look at the unit or
measure.

## 4. What a control sends

```
c3hwd watch                          # all events
c3hwd watch --mcu in --id 0x14       # the DMPS3 front panel buttons
c3hwd watch --name 'input.*'         # the named signals of the inputs
c3hwd watch --all                    # also the fan and the raw packets
```

Start `c3hwd watch`, then press a button, turn the knob, or connect a
source to an input, and read the lines. Each line has the time, the
direction (`rx`: the MCU reported it, `tx`: c3hwd sent it to the MCU,
for a flow, the editor or the command line), the MCU, pipe and ID, the
join, the raw value, and the name and the value in the units of the
table if the join has a name. A received join shows only when its value
changes: a button gives a press (`true`) and a release (`false`). The
filter takes `--mcu`, `--id`, `--join N` or `--join N-M`, `--kind` and
`--name` (`*` matches any text). Numbers are decimal or hex (`0x14`).
The live log on the Joins page in Node-RED shows the same.

## 5. The packets

When a join is not enough, for example for packets that are no join (the
knob of the DMPS3 sends packet type 0x29), turn on the trace:

```
c3hwd trace on
tail -f /var/log/c3hwd.log
c3hwd trace off
```

Each packet and each request is one line: `T <microseconds> rx in/1
<hex>` from an MCU, `tx` to an MCU, `req` for a request of a client. A
packet is `[ID][LEN][TYPE][payload]`: TYPE 0x00 digital, 0x14 analog,
0x15 serial. The trace makes the log grow fast. Turn it off when you are
done.

## 6. The MCU consoles

```
c3hwd console in VER
c3hwd console out UPTIME
c3hwd console in HELP
c3hwd console iop VERSION     # the I/O processor of the CP3N
```

The command goes through the running c3hwd and prints the reply. The
`c3-rcon` node does the same in Node-RED. See the warning above.

## 7. The I2C devices

```
i2cdetect -l                 # the buses
i2cdetect -y -r 2            # the devices on bus 2 (read only scan)
i2cdump -y 2 0x74            # the registers of one device
```

On the i.MX53 module, bus `i2c-0` is I2C1 (the PMIC at 0x48), `i2c-1` is
I2C2, and `i2c-2` is I2C3 (on the CP3 family, the I/O expander of the
base board at 0x74). `UU` in `i2cdetect` means that a driver uses the
address: read its values from the driver, for example in
`/sys/class/hwmon`. See the warning above about writes.

## 8. The GPIO lines and the LEDs

```
gpiodetect                   # the GPIO chips
gpioinfo                     # every line: direction, value, user
gpioget -c gpiochip1 30      # read GPIO2_30
gpiomon -c gpiochip0 8       # show each change of GPIO1_8
cat /sys/kernel/debug/gpio   # the lines that drivers use
```

`gpiochip0` to `gpiochip6` are GPIO1 to GPIO7 of the i.MX53: GPIO2_30
is `gpiochip1` line 30. On the CP3N, `gpiochip7` is the I/O expander.
A line that a driver uses (in `gpioinfo` with a consumer) gives
"Resource busy": read it from its driver, for example the LEDs in
`/sys/class/leds`.
`gpioset -c gpiochip1 31=0` drives a line low while it runs (Ctrl-C ends
it). The line then stays an output: reboot to restore it. See the
warning above.

To find which LED is which, blink a kernel LED slowly and look at the
unit:

```
ls /sys/class/leds
echo timer > /sys/class/leds/msg/trigger
echo 2000 > /sys/class/leds/msg/delay_on
echo 2000 > /sys/class/leds/msg/delay_off
echo none > /sys/class/leds/msg/trigger     # stop
```

On the CP3N, the front PWR LED shows only the supply: no line of the CPU
changes it, so it has no kernel LED. The LED `status` is a green LED
inside the case.

## 9. Keep what you found

- New signals: put the rows into `/etc/c3hwd/joinmap-<model>.tsv`, with
  names that follow the rules in [models.md](models.md), and restart
  c3hwd (`rc-service c3hwd restart`). Check them with `c3hwd joins` and
  `c3hwd watch`. Then add the file to `rootfs/` in this repository.
- New hardware (LEDs, buttons, I2C devices): add them to the device tree
  of the model ([models.md](models.md)).
- Open an issue with the report of step 1 and what you found.
