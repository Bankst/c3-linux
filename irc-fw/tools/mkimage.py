#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Images of the IR controller firmware (src/layout.h, src/slots.h).

  mkimage.py fix APP.bin BASE        pad to 4 bytes, write len and crc
                                     into the image header
  mkimage.py swd STAGE.bin A.bin OUT one file for the first load by SWD
                                     at 0x08003800: the stage with its
                                     loader CRC, slot A, the state page
                                     of slot A (seq 1, confirmed) and an
                                     empty slot B
  mkimage.py check FILE [BASE]       the check of the stock loader on a
                                     flash image that starts at
                                     0x08003800 (or at BASE)
"""
import struct
import sys
import zlib

STAGE_SIZE = 0x800
SLOT_SIZE = 0xC000
STATE_OFF = SLOT_SIZE - 0x400
HDR_OFF = 0xEC
CRC_OFF = HDR_OFF + 12
MAGIC = 0x52493343
SLOT_A = 0x08004000
STAGE = 0x08003800
LOADER_HDR = 0x080038EC     # app header that the stock loader reads


def fix(path, base):
    img = bytearray(open(path, 'rb').read())
    img += b'\xff' * (-len(img) % 4)
    magic, hbase = struct.unpack_from('<II', img, HDR_OFF)
    if magic != MAGIC or hbase != base:
        sys.exit('%s: no image header for 0x%08X' % (path, base))
    if len(img) > STATE_OFF:
        sys.exit('%s: %d bytes, more than the slot holds' % (path, len(img)))
    struct.pack_into('<I', img, HDR_OFF + 8, len(img))
    crc = zlib.crc32(bytes(img[:CRC_OFF]))
    crc = zlib.crc32(bytes(img[CRC_OFF + 4:]), crc)
    struct.pack_into('<I', img, CRC_OFF, crc)
    open(path, 'wb').write(img)
    print('%s: %d bytes, crc %08x' % (path, len(img), crc))


def crc16_xmodem(data):
    """CRC-16/XMODEM (poly 0x1021, init 0), as the stock loader."""
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = (crc << 1) ^ 0x1021 if crc & 0x8000 else crc << 1
        crc &= 0xFFFF
    return crc


def loader_check(img, base=STAGE):
    """The check of the stock loader before it starts the app: the
    header prefix starts with "IR", and the CRC-16 of crc_start..crc_end
    (inclusive) is the 16-bit word at crc_addr. None or the error."""
    h = LOADER_HDR - base
    if len(img) < h + 0x24:
        return 'no app header'
    crc_addr, start, end = struct.unpack_from('<III', img, h)
    if img[h + 12:h + 14] != b'IR':
        return 'the header prefix is not "IR"'
    a, s, e = crc_addr - base, start - base, end - base
    if not (0 <= s <= e < len(img) and 0 <= a <= len(img) - 2):
        return 'the CRC range is outside the image'
    crc = crc16_xmodem(img[s:e + 1])
    if crc != struct.unpack_from('<H', img, a)[0]:
        return 'CRC %04x, stored %04x' % (crc, struct.unpack_from('<H', img, a)[0])
    return None


def swd(stage_path, a_path, out_path):
    stage = open(stage_path, 'rb').read()
    a = open(a_path, 'rb').read()
    if len(stage) > STAGE_SIZE - 2:
        sys.exit('the stage is %d bytes, more than %d' % (len(stage), STAGE_SIZE - 2))
    if struct.unpack_from('<I', a, HDR_OFF + 4)[0] != SLOT_A:
        sys.exit('%s is not linked for slot A' % a_path)
    # seq 1, confirmed, not failed, no tries used, check word ~seq
    state = struct.pack('<7H', 1, 0, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFF, 0xFFFE)
    out = bytearray(stage + b'\xff' * (STAGE_SIZE - len(stage)))
    struct.pack_into('<H', out, STAGE_SIZE - 2, crc16_xmodem(out[:STAGE_SIZE - 2]))
    err = loader_check(out)
    if err:
        sys.exit('%s: the stock loader would not start the stage: %s' % (stage_path, err))
    out += a + b'\xff' * (STATE_OFF - len(a))
    out += state + b'\xff' * (0x400 - len(state))
    # Slot B empty, also with a tool that erases only what it writes: an
    # old slot B with a higher seq would start instead of slot A.
    out += b'\xff' * SLOT_SIZE
    open(out_path, 'wb').write(out)
    print('%s: %d bytes for 0x08003800' % (out_path, len(out)))


if __name__ == '__main__':
    if len(sys.argv) == 4 and sys.argv[1] == 'fix':
        fix(sys.argv[2], int(sys.argv[3], 0))
    elif len(sys.argv) == 5 and sys.argv[1] == 'swd':
        swd(sys.argv[2], sys.argv[3], sys.argv[4])
    elif len(sys.argv) in (3, 4) and sys.argv[1] == 'check':
        img = open(sys.argv[2], 'rb').read()
        err = loader_check(img, int(sys.argv[3], 0) if len(sys.argv) == 4 else STAGE)
        print('%s: %s' % (sys.argv[2], err or 'the stock loader starts it'))
        sys.exit(1 if err else 0)
    else:
        sys.exit(__doc__)
