#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Write test/vectors.h: IR frames as mark/space times in us, with the
expected decode. The encoders follow the protocol descriptions (and
c3hwd/src/irproto.rs for NEC, RC5, Sony and Samsung), independent of
src/irdecode.c.

    test/vectors.py > test/vectors.h
"""
import random

PROTO = {"nec": 1, "rc5": 2, "rc6": 3, "sony": 4, "samsung": 5, "jvc": 6,
         "sharp": 7, "panasonic": 8, "none": 0}


def lsb(v, n):
    return [(v >> i) & 1 for i in range(n)]


def pulse_distance(head, mark, s0, s1, bits, stop=True):
    t = list(head)
    for b in bits:
        t += [mark, s1 if b else s0]
    if stop:
        t += [mark]
    return t


def merge(levels, unit):
    """levels: list of (on, units). Returns marks and spaces, first a mark."""
    out, last = [], None
    for on, k in levels:
        if last == on:
            out[-1] += k * unit
        else:
            out.append(k * unit)
            last = on
    if not levels[0][0]:
        out.pop(0)
    return out


def nec(a, c):
    return pulse_distance([9000, 4500], 560, 560, 1690,
                          lsb(a, 8) + lsb(~a & 0xFF, 8) + lsb(c, 8) + lsb(~c & 0xFF, 8))


def nec_ext(a16, c):
    return pulse_distance([9000, 4500], 560, 560, 1690,
                          lsb(a16, 16) + lsb(c, 8) + lsb(~c & 0xFF, 8))


def samsung(a, c):
    return pulse_distance([4500, 4500], 560, 560, 1690,
                          lsb(a, 8) + lsb(a, 8) + lsb(c, 8) + lsb(~c & 0xFF, 8))


def jvc(a, c, head=True):
    return pulse_distance([8400, 4200] if head else [], 526, 526, 1574, lsb(a, 8) + lsb(c, 8))


def panasonic(data):
    bits = []
    for b in data:
        bits += lsb(b, 8)
    return pulse_distance([3456, 1728], 432, 432, 1296, bits)


def sharp(a, c, second=False):
    cc = (~c & 0xFF) if second else c
    return pulse_distance([], 320, 680, 1680,
                          lsb(a, 5) + lsb(cc, 8) + [0 if second else 1, 1 if second else 0])


def sony(a, c, bits):
    word = c | (a << 7)
    t = [2400, 600]
    for b in lsb(word, bits):
        t += [1200 if b else 600, 600]
    return t[:-1]  # the last space is the gap


def rc5(a, c, toggle):
    bits = [1, 0 if c & 0x40 else 1, toggle] + [(a >> i) & 1 for i in range(4, -1, -1)] + \
        [(c >> i) & 1 for i in range(5, -1, -1)]
    lv = []
    for b in bits:
        lv += [(0, 1), (1, 1)] if b else [(1, 1), (0, 1)]
    t = merge(lv, 889)
    return t[:-1] if len(t) % 2 == 0 else t  # drop a final space


def rc6(a, c, toggle):
    lv = [(1, 6), (0, 2), (1, 1), (0, 1)]          # leader, start bit 1
    for _ in range(3):
        lv += [(0, 1), (1, 1)]                      # mode 0
    lv += [(1, 2), (0, 2)] if toggle else [(0, 2), (1, 2)]
    for b in [(a >> i) & 1 for i in range(7, -1, -1)] + [(c >> i) & 1 for i in range(7, -1, -1)]:
        lv += [(1, 1), (0, 1)] if b else [(0, 1), (1, 1)]
    t = merge(lv, 444)
    t[0], t[1] = 2666, 889 if t[1] == 888 else t[1]
    return t[:-1] if len(t) % 2 == 0 else t


def nec_repeat():
    return [9000, 2250, 560]


# (name, times, proto, address, command, toggle, repeat)
CASES = [
    ("nec topping power", nec(0x88, 0x18), "nec", 0x88, 0x18, 0, 0),
    ("nec 0x04/0x08", nec(0x04, 0x08), "nec", 0x04, 0x08, 0, 0),
    ("nec extended", nec_ext(0x7F01, 0x45), "nec", 0x7F01, 0x45, 0, 0),
    ("nec repeat", nec_repeat(), "nec", 0, 0, 0, 1),
    ("samsung 7/2", samsung(7, 2), "samsung", 7, 2, 0, 0),
    ("samsung 0xE0/0x40", samsung(0xE0, 0x40), "samsung", 0xE0, 0x40, 0, 0),
    ("jvc 0x03/0x17", jvc(0x03, 0x17), "jvc", 0x03, 0x17, 0, 0),
    ("jvc repeat", jvc(0x03, 0x17, head=False), "jvc", 0x03, 0x17, 0, 1),
    ("panasonic tv power", panasonic([0x02, 0x20, 0x80, 0x00, 0x3D, 0xBD]), "panasonic", 0x2002, 0x3D, 0, 0),
    ("sharp 5/42", sharp(5, 42), "sharp", 5, 42, 0, 0),
    ("sharp 5/42 second", sharp(5, 42, second=True), "sharp", 5, 42, 0, 1),
    ("sony12 1/21", sony(1, 21, 12), "sony", 1, 21, 0, 0),
    ("sony15 0x97/0x2F", sony(0x97, 0x2F, 15), "sony", 0x97, 0x2F, 0, 0),
    ("sony20 0x1A3/0x05", sony(0x1A3, 0x05, 20), "sony", 0x1A3, 0x05, 0, 0),
    ("rc5 5/42", rc5(5, 42, 0), "rc5", 5, 42, 0, 0),
    ("rc5 0/12 toggle", rc5(0, 12, 1), "rc5", 0, 12, 1, 0),
    ("rc5 31/63", rc5(31, 63, 1), "rc5", 31, 63, 1, 0),
    ("rc5 extended 3/100", rc5(3, 100, 0), "rc5", 3, 100, 0, 0),
    ("rc6 5/42", rc6(5, 42, 0), "rc6", 5, 42, 0, 0),
    ("rc6 0/12 toggle", rc6(0, 12, 1), "rc6", 0, 12, 1, 0),
    ("rc6 0xFF/0xFF", rc6(0xFF, 0xFF, 0), "rc6", 0xFF, 0xFF, 0, 0),
    ("noise", [300, 4000, 1200, 300, 7000, 300], "none", 0, 0, 0, 0),
    ("one mark", [560], "none", 0, 0, 0, 0),
    ("nec cut short", nec(0x88, 0x18)[:40], "none", 0, 0, 0, 0),
]


def variants(times):
    """The clean frame, with a gap, with a receiver-like distortion, and
    with jitter."""
    rnd = random.Random(sum(times) * len(times))
    yield "clean", times
    yield "gap", times + [20000]
    yield "receiver", [x + 120 if i % 2 == 0 else max(x - 120, 50) for i, x in enumerate(times)]
    yield "jitter", [max(int(x * rnd.uniform(0.92, 1.08)), 50) for x in times]


def main():
    print("/* Made by test/vectors.py. Do not edit. */")
    print("struct vector { const char *name; int n; const uint16_t *t;")
    print("    uint8_t proto, toggle, repeat; uint16_t address, command; };")
    rows = []
    k = 0
    for name, times, proto, a, c, tog, rep in CASES:
        for vname, t in variants(times):
            if proto == "none" and vname != "clean":
                continue
            print("static const uint16_t t%d[] = { %s };" % (k, ", ".join(str(int(x)) for x in t)))
            rows.append('    { "%s (%s)", %d, t%d, %d, %d, %d, 0x%X, 0x%X },'
                        % (name, vname, len(t), k, PROTO[proto], tog, rep, a, c))
            k += 1
    print("static const struct vector vectors[] = {")
    print("\n".join(rows))
    print("};")


main()
