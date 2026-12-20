#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Write docs/signals.md from the signal tables (rootfs/joinmap*.tsv).

    tools/mksignals.py [OUT.md]

With no OUT.md, the text goes to stdout. ci/lint.sh compares the output
with docs/signals.md, so the doc cannot fall behind the tables.

Signals that are the same for each input (input.1.h_res to
input.8.h_res) become one row: input.N.h_res, with the numbers of N.
"""
import glob
import os
import re
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

HEAD = """# Signals

<!-- Made by tools/mksignals.py from rootfs/joinmap*.tsv. Do not edit:
     change the tables and run the tool. -->

The named signals of c3hwd. A flow uses them with the `c3-signal` node of
Node-RED, or with the requests `get` and `set` on the c3hwd socket. The
values are in the units of this list: dB as dB, choices by name, on and
off as true and false. c3hwd refuses a value out of the range or not in
the list.

A row with `N` stands for one signal per number in the column N, for
example `input.N.h_res` with N = 1-8 for `input.1.h_res` to
`input.8.h_res`. On the DMPS3-4K-100-C, inputs 1-4 are VGA 1-4 and inputs
5-8 are HDMI 1-4. The DMPS3-4K-150-C adds inputs 9 and 10: DM 1 and DM 2.

| Access | Meaning |
|---|---|
| read | The MCU reports the value. `c3-signal` gives it at start and on each change. |
| set | c3hwd sends the value to the MCU. There is no feedback. |
| read, set | Both. |
| event | c3hwd sends an event, with no stored value (the knob). |

| Confidence | Meaning |
|---|---|
| live | Tested on a unit. |
| inferred | From the stock firmware or from a pattern, not tested. |
| code | From the code of the stock program. |
| guess | Not sure. `{"cmd":"names"}` and the picker of `c3-signal` hide these unless asked. |

On a unit, `c3hwd signals` lists the signals of its board, with the
current values. The tables and their columns: [models.md](models.md),
section "Add signals".
"""


def num(s):
    s = (s or "").strip()
    if not s:
        return None
    return int(s, 16) if s.lower().startswith("0x") else int(s)


def fmt(v):
    return f"{v:g}"


def read(path):
    lines = [l.rstrip("\n") for l in open(path) if l.strip() and not l.startswith("#")]
    head = lines[0].split("\t")
    return [dict(zip(head, l.split("\t") + [""] * len(head))) for l in lines[1:]]


def values_text(r):
    t = r.get("type", "")
    if t == "enum":
        return ", ".join(v.split("=", 1)[1] for v in r["values"].split(",") if v)
    if t in ("text", "bytes"):
        return "text" if t == "text" else "bytes (hex)"
    if t == "clicks":
        return "whole clicks, + or -"
    parts = []
    f = float(r.get("factor") or 1)
    lo, hi = num(r.get("min")), num(r.get("max"))
    if lo is not None and hi is not None:
        parts.append(f"{fmt(lo * f)} to {fmt(hi * f)}")
    elif lo is not None:
        parts.append(f"from {fmt(lo * f)}")
    elif hi is not None:
        parts.append(f"to {fmt(hi * f)}")
    if r.get("unit"):
        parts.append(r["unit"])
    if t == "bool_inv":
        return "true, false (inverted wire)"
    if t == "bool":
        return "true, false"
    return " ".join(parts)


def access(r):
    if r["mcu"] == "host":
        return "flow"
    if r["kind"] == "knob":
        return "event"
    ctl = bool(r.get("join_ctl")) or r.get("ctl_mode", "").startswith("pair:")
    fb = bool(r.get("join_fb"))
    return "read, set" if ctl and fb else "set" if ctl else "read"


def cell(s):
    return (s or "").replace("|", "\\|")


def compact(ns):
    """[1, 2, 3, 5] -> "1-3, 5" """
    ns = sorted(set(ns))
    out, i = [], 0
    while i < len(ns):
        j = i
        while j + 1 < len(ns) and ns[j + 1] == ns[j] + 1:
            j += 1
        out.append(str(ns[i]) if i == j else f"{ns[i]}-{ns[j]}")
        i = j + 1
    return ", ".join(out)


def rows_of(rows, with_type=True):
    """Merges the rows that differ only in one number of the name."""
    groups = {}
    order = []
    for r in rows:
        # "input.5.h_res" and "relay.5": the number is a word of the name.
        m = re.match(r"^([a-z_]+)\.(\d+)(\..+)?$", r["name"])
        pattern, n = (f"{m.group(1)}.N{m.group(3) or ''}", int(m.group(2))) if m else (r["name"], None)
        note = r.get("note", "")
        if r.get("alias"):
            old = ", ".join(f"`{a.strip()}`" for a in r["alias"].split(",") if a.strip())
            note = (note + ". " if note else "") + "Old name: " + old
        key = (pattern, r.get("type", ""), values_text(r), access(r), r.get("confidence", ""), note)
        if key not in groups:
            groups[key] = []
            order.append(key)
        groups[key].append(n)
    out = []
    for key in order:
        pattern, t, vals, acc, conf, note = key
        ns = [n for n in groups[key] if n is not None]
        name = pattern if ns else pattern
        if ns and len(ns) == 1:
            name = re.sub(r"\.N(\.|$)", lambda m: f".{ns[0]}{m.group(1)}", pattern, count=1)
            ns = []
        out.append((name, compact(ns), t, vals, acc, conf, note))
    return out


def table(rows, title):
    out = [f"### {title}", "", "| Signal | N | Type | Values | Access | Confidence | Note |", "|---|---|---|---|---|---|---|"]
    for name, ns, t, vals, acc, conf, note in rows_of(rows):
        out.append(f"| `{name}` | {ns} | {t} | {cell(vals)} | {acc} | {conf} | {cell(note)} |")
    out.append("")
    return out


def main():
    # The order of the layers: the table for every board, the families,
    # then the models (a model name has more words than its family name).
    files = sorted(glob.glob(os.path.join(ROOT, "rootfs", "joinmap*.tsv")),
                   key=lambda p: (os.path.basename(p).count("-"), os.path.basename(p)))
    out = [HEAD]
    for path in files:
        base = os.path.basename(path)
        rows = read(path)
        mcu = [r for r in rows if r["mcu"] in ("in", "out", "iop")]
        host = [r for r in rows if r["mcu"] == "host"]
        other = [r for r in rows if r["mcu"] not in ("in", "out", "iop", "host")]
        if base == "joinmap.tsv":
            what = "every board"
        else:
            what = "boards with crestron," + base[8:-4] + " in the compatible list"
        out += [f"## {base} ({what})", ""]
        areas = []
        for r in mcu:
            a = r["name"].split(".")[0]
            if a not in areas:
                areas.append(a)
        for a in areas:
            out += table([r for r in mcu if r["name"].split(".")[0] == a], a)
        if host:
            out += ["### Flow signals", "",
                    "Signals of the stock program that have no MCU join. A flow can do them (for example "
                    "`device.front_panel_lock`: the lockout switch of the Dashboard template). c3hwd does not "
                    "serve them.", ""]
            out += table(host, "flow")[2:]
        if other:
            out += ["### Not placed yet", "",
                    "Signals of the stock program with no join found yet. c3hwd does not load them.", ""]
            out += table(other, "unplaced")[2:]
    text = "\n".join(out).rstrip("\n") + "\n"
    if len(sys.argv) > 1:
        with open(sys.argv[1], "w") as f:
            f.write(text)
    else:
        sys.stdout.write(text)


main()
