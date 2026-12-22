// SPDX-License-Identifier: GPL-2.0-or-later
//! The c3-linux IR controller firmware of the DMPS3 (irc-fw): its slots and
//! its update over the OUT MCU. The firmware has two app slots (A, B). An
//! update writes the slot that does not run, with the image linked for
//! that slot (irc-a.bin or irc-b.bin), then the IR controller restarts in
//! it. The first packet from the OUT confirms the new image. If it does not
//! start, the start stage goes back to the old one (irc-fw/src/slots.h).
//!
//! Commands are type 0x16 packets with port 0xC3 (the OUT forwards them
//! unchanged), replies are type 0x09 `7F SUB ...`.

use crate::cresnet::Packet;
use crate::ports::{ID_IR_IN, ID_IR_OUT};
use serde_json::{json, Value};

/// The link addresses of slot A and slot B.
pub const SLOTS: [u32; 2] = [0x0800_4000, 0x0801_0000];
/// Where the images are when the request gives no "dir".
pub const DIR: &str = "/usr/local/share/c3hwd/irc-fw";
pub const SUB_INFO: u8 = 0x11;
pub const SUB_BEGIN: u8 = 0x15;
pub const SUB_DATA: u8 = 0x16;
pub const SUB_END: u8 = 0x17;
pub const SUB_RESET: u8 = 0x18;
pub const SUB_ROLLBACK: u8 = 0x19;
pub const SUB_STATUS: u8 = 0x1A;
/// The status codes of the firmware (UPD_* in slots.h).
pub const ST_OK: u8 = 0;
pub const ST_OFFSET: u8 = 4;
const ST_NAMES: [&str; 8] = [
    "ok",
    "no update started, or a code plays",
    "the image is not for the free slot",
    "bad length",
    "not the next part",
    "flash error",
    "the written image is not good",
    "the running image is not confirmed yet",
];

const HDR_OFF: usize = 0xEC;
const CRC_OFF: usize = HDR_OFF + 12;
const MAGIC: u32 = 0x5249_3343; // "C3IR"
const IMG_MIN: usize = 0x10C;
const IMG_MAX: usize = 0xBC00;

pub fn status_name(st: u8) -> String {
    ST_NAMES.get(st as usize).map(|s| s.to_string()).unwrap_or_else(|| format!("status {}", st))
}

pub fn slot_name(slot: usize) -> &'static str {
    if slot == 0 {
        "a"
    } else {
        "b"
    }
}

/// CRC-32 (IEEE, as zlib.crc32), chained: crc32(crc32(0, a), b) = crc32(0, a + b).
pub fn crc32(crc: u32, d: &[u8]) -> u32 {
    let mut c = !crc;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 };
        }
    }
    !c
}

fn le32(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

/// An app image of the firmware, checked.
#[derive(Debug)]
pub struct Image {
    pub base: u32,
    pub len: usize,
    pub crc: u32,
    pub version: String,
}

pub fn image(b: &[u8]) -> Result<Image, String> {
    if b.len() < IMG_MIN || b.len() > IMG_MAX || b.len() % 4 != 0 {
        return Err(format!("irc image: {} bytes", b.len()));
    }
    if le32(b, HDR_OFF) != MAGIC {
        return Err("irc image: no image header".into());
    }
    let (base, len, crc) = (le32(b, HDR_OFF + 4), le32(b, HDR_OFF + 8) as usize, le32(b, CRC_OFF));
    if len != b.len() {
        return Err(format!("irc image: the header gives {} bytes, the file has {}", len, b.len()));
    }
    if crc32(crc32(0, &b[..CRC_OFF]), &b[CRC_OFF + 4..]) != crc {
        return Err("irc image: CRC error".into());
    }
    let v = &b[HDR_OFF + 16..HDR_OFF + 32];
    let version = String::from_utf8_lossy(&v[..v.iter().position(|&c| c == 0).unwrap_or(v.len())]).to_string();
    Ok(Image { base, len, crc, version })
}

/// A command `16 C3 SUB data`.
pub fn packet(sub: u8, data: &[u8]) -> Packet {
    let mut d = vec![0xC3, sub];
    d.extend_from_slice(data);
    Packet::new(ID_IR_OUT, 0x16, &d)
}

pub fn begin(img: &Image) -> Packet {
    let mut d = Vec::with_capacity(12);
    d.extend_from_slice(&img.base.to_le_bytes());
    d.extend_from_slice(&(img.len as u32).to_le_bytes());
    d.extend_from_slice(&img.crc.to_le_bytes());
    packet(SUB_BEGIN, &d)
}

/// One part of the image at `off`. The packet LEN (one byte) limits a part
/// to 250 bytes.
pub fn data(off: usize, part: &[u8]) -> Packet {
    let mut d = Vec::with_capacity(part.len() + 2);
    d.extend_from_slice(&(off as u16).to_le_bytes());
    d.extend_from_slice(part);
    packet(SUB_DATA, &d)
}

/// The reply to a command: (sub, data).
pub fn reply(p: &Packet) -> Option<(u8, Vec<u8>)> {
    if p.id == ID_IR_IN && p.ptype == 0x09 && p.payload.len() >= 2 && p.payload[0] == 0x7F {
        Some((p.payload[1], p.payload[2..].to_vec()))
    } else {
        None
    }
}

/// The running slot from a status reply.
pub fn running(d: &[u8]) -> Option<usize> {
    (d.len() >= 9 && d[0] < 2).then_some(d[0] as usize)
}

/// A status reply as JSON: the running slot and the state of each slot.
pub fn status(d: &[u8]) -> Option<Value> {
    let run = running(d)?;
    let slots: Vec<Value> = (0..2)
        .map(|s| {
            let f = d[1 + 4 * s];
            json!({
                "slot": slot_name(s),
                "image_ok": f & 0x01 != 0,
                "committed": f & 0x02 != 0,
                "confirmed": f & 0x04 != 0,
                "failed": f & 0x08 != 0,
                "bootable": f & 0x10 != 0,
                "seq": u16::from_le_bytes([d[2 + 4 * s], d[3 + 4 * s]]),
                "tries": d[4 + 4 * s],
            })
        })
        .collect();
    Some(json!({"running": slot_name(run), "slots": slots}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image as irc-fw/tools/mkimage.py makes it.
    fn test_image(base: u32, len: usize) -> Vec<u8> {
        let mut b: Vec<u8> = (0..len).map(|i| (i * 7) as u8).collect();
        b[HDR_OFF..HDR_OFF + 4].copy_from_slice(&MAGIC.to_le_bytes());
        b[HDR_OFF + 4..HDR_OFF + 8].copy_from_slice(&base.to_le_bytes());
        b[HDR_OFF + 8..HDR_OFF + 12].copy_from_slice(&(len as u32).to_le_bytes());
        b[HDR_OFF + 16..HDR_OFF + 32].copy_from_slice(b"irc 0.2\0\0\0\0\0\0\0\0\0");
        let crc = crc32(crc32(0, &b[..CRC_OFF]), &b[CRC_OFF + 4..]);
        b[CRC_OFF..CRC_OFF + 4].copy_from_slice(&crc.to_le_bytes());
        b
    }

    #[test]
    fn crc() {
        assert_eq!(crc32(0, b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(crc32(0, b"1234"), b"56789"), 0xCBF4_3926);
    }

    #[test]
    fn images() {
        let b = test_image(SLOTS[1], 4096);
        let i = image(&b).unwrap();
        assert_eq!((i.base, i.len, i.version.as_str()), (SLOTS[1], 4096, "irc 0.2"));
        let mut bad = b.clone();
        bad[3000] ^= 1;
        assert!(image(&bad).is_err());
        assert!(image(&b[..4092]).is_err());
        let p = begin(&i).encode();
        assert_eq!(&p[..5], &[0x11, 0x0F, 0x16, 0xC3, 0x15]);
        assert_eq!(&p[5..9], &[0x00, 0x00, 0x01, 0x08]);
        assert_eq!(&p[9..13], &[0x00, 0x10, 0x00, 0x00]);
        let p = data(0x1234, &b[..250]).encode();
        assert_eq!(&p[..7], &[0x11, 0xFF, 0x16, 0xC3, 0x16, 0x34, 0x12]);
        assert_eq!(p.len(), 257);
    }

    #[test]
    fn replies() {
        let p = Packet::new(ID_IR_IN, 0x09, &[0x7F, 0x16, 0, 0x80, 0x00]);
        assert_eq!(reply(&p), Some((0x16, vec![0, 0x80, 0])));
        assert_eq!(reply(&Packet::new(ID_IR_IN, 0x09, &[0x78, 1, 2])), None);
        let s = status(&[1, 0x17, 1, 0, 0, 0x13, 2, 0, 1]).unwrap();
        assert_eq!(s["running"], "b");
        assert_eq!(s["slots"][0]["confirmed"], true);
        assert_eq!(s["slots"][1]["confirmed"], false);
        assert_eq!(s["slots"][1]["seq"], 2);
        assert_eq!(s["slots"][1]["tries"], 1);
        assert!(status(&[2, 0, 0, 0, 0, 0, 0, 0, 0]).is_none());
    }
}
