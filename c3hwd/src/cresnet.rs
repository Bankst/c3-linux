// SPDX-License-Identifier: GPL-2.0-or-later
//! Cresnet packets as the DMPS3 MCUs carry them on USB bulk pipes.
//!
//! A packet is `[ID][LEN][TYPE][payload]`, LEN + 2 bytes in total (LEN
//! counts TYPE and the payload). There is no sync byte and no checksum:
//! USB CRC is the only check. A packet can span several 64-byte USB
//! packets. The host sends with ID 0xF0, or 0xFF for broadcast and the
//! remote console.

use std::fmt;

pub const ID_HOST: u8 = 0xF0;
pub const ID_BROADCAST: u8 = 0xFF;

pub const T_DIGITAL: u8 = 0x00;
// T_ANALOG and T_CONTROL complete the table of packet types. c3hwd does
// not send or parse them.
#[allow(dead_code)]
pub const T_ANALOG: u8 = 0x01;
pub const T_TEXT: u8 = 0x02;
pub const T_UPDATE_REQUEST: u8 = 0x03;
#[allow(dead_code)]
pub const T_CONTROL: u8 = 0x04;
pub const T_DIGITAL_ALT: u8 = 0x0E;
pub const T_ANALOG_ALT: u8 = 0x14;
pub const T_SERIAL: u8 = 0x15;
pub const T_RCON: u8 = 0x1F;

/// DMPS3 IN MCU, pipe 1: the switcher (auto mode on digital join 350).
pub const ID_SWITCH: u8 = 0x00;
/// DMPS3 IN MCU, pipe 1: the audio (master volumes, mutes).
pub const ID_AUDIO: u8 = 0x0D;
/// DMPS3 front panel, pipe 2: buttons and LEDs (IN MCU), knob (OUT MCU).
pub const ID_PANEL: u8 = 0x14;
/// The knob packet type of the OUT MCU: payload[4..6] = int16 steps.
pub const T_KNOB: u8 = 0x29;
/// The auto mode join of the DMPS3 switcher.
pub const J_AUTO: u16 = 350;

/// A digital join: a press is "on", a release is "off".
pub fn digital(id: u8, join: u16, on: bool) -> Packet {
    let hi = ((join >> 8) as u8 & 0x7f) | if on { 0 } else { 0x80 };
    Packet::new(id, T_DIGITAL, &[join as u8, hi])
}

/// Analog joins in one packet, signed values as two's complement.
pub fn analog(id: u8, pairs: &[(u16, i32)]) -> Packet {
    let mut d = Vec::with_capacity(pairs.len() * 4);
    for &(j, v) in pairs {
        d.extend(j.to_be_bytes());
        d.extend(((v as i64 & 0xffff) as u16).to_be_bytes());
    }
    Packet::new(id, T_ANALOG_ALT, &d)
}

#[derive(Clone, PartialEq, Eq)]
pub struct Packet {
    pub id: u8,
    pub ptype: u8,
    pub payload: Vec<u8>,
}

impl Packet {
    pub fn new(id: u8, ptype: u8, payload: &[u8]) -> Packet {
        Packet { id, ptype, payload: payload.to_vec() }
    }

    /// The bytes on the wire. Panics if the payload is longer than 254 bytes.
    pub fn encode(&self) -> Vec<u8> {
        assert!(self.payload.len() <= 254, "Cresnet payload too long");
        let mut v = Vec::with_capacity(self.payload.len() + 3);
        v.push(self.id);
        v.push((self.payload.len() + 1) as u8);
        v.push(self.ptype);
        v.extend_from_slice(&self.payload);
        v
    }

    /// The update request: the MCU answers with its full state. The MCUs
    /// answer it only when it is sent to the broadcast ID 0xFF (tested on
    /// the DMPS3 IN and OUT MCUs: no answer to ID 0xF0).
    pub fn update_request() -> Packet {
        Packet::new(ID_BROADCAST, T_UPDATE_REQUEST, &[0x00])
    }

    /// A remote console line, for example "VER -V".
    pub fn rcon(line: &str) -> Packet {
        let mut p = vec![0x00];
        p.extend_from_slice(line.as_bytes());
        p.extend_from_slice(b"\r\n");
        Packet::new(ID_BROADCAST, T_RCON, &p)
    }

    /// Digital joins: pairs (lo, hi). join = lo + (hi & 0x7f) * 256, hi bit 7 set = off.
    pub fn digital_joins(&self) -> Vec<(u16, bool)> {
        if self.ptype != T_DIGITAL && self.ptype != T_DIGITAL_ALT {
            return Vec::new();
        }
        self.payload
            .chunks_exact(2)
            .map(|c| (c[0] as u16 + ((c[1] & 0x7f) as u16) * 256, c[1] & 0x80 == 0))
            .collect()
    }

    /// Analog joins (type 0x14): groups of join16 BE and value16 BE.
    pub fn analog_joins(&self) -> Vec<(u16, u16)> {
        if self.ptype != T_ANALOG_ALT {
            return Vec::new();
        }
        self.payload
            .chunks_exact(4)
            .map(|c| (u16::from_be_bytes([c[0], c[1]]), u16::from_be_bytes([c[2], c[3]])))
            .collect()
    }
}

impl fmt::Debug for Packet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "id={:02x} type={:02x} len={}", self.id, self.ptype, self.payload.len() + 1)?;
        let d = self.digital_joins();
        let a = self.analog_joins();
        if !d.is_empty() {
            write!(f, " digital")?;
            for (j, on) in d {
                write!(f, " {}={}", j, on as u8)?;
            }
        } else if !a.is_empty() {
            write!(f, " analog")?;
            for (j, v) in a {
                write!(f, " {}={}", j, v)?;
            }
        } else if self.ptype == T_RCON || self.ptype == T_TEXT || self.ptype == T_SERIAL {
            write!(f, " text {:?}", String::from_utf8_lossy(&self.payload))?;
        } else {
            write!(f, " payload")?;
            for b in &self.payload {
                write!(f, " {:02x}", b)?;
            }
        }
        Ok(())
    }
}

/// Splits a byte stream from a bulk IN pipe into packets.
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            if self.buf.len() < 2 {
                break;
            }
            let len = self.buf[1] as usize;
            if len == 0 {
                // Not a valid packet start: drop one byte and resynchronize.
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < len + 2 {
                break;
            }
            let pkt: Vec<u8> = self.buf.drain(..len + 2).collect();
            out.push(Packet { id: pkt[0], ptype: pkt[2], payload: pkt[3..].to_vec() });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_split() {
        let p = Packet::new(ID_HOST, T_UPDATE_REQUEST, &[0]);
        assert_eq!(p.encode(), vec![0xF0, 0x02, 0x03, 0x00]);
        let mut d = Decoder::default();
        let mut bytes = p.encode();
        bytes.extend(Packet::rcon("VER").encode());
        let (a, b) = bytes.split_at(5);
        assert_eq!(d.push(a).len(), 1);
        let rest = d.push(b);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0].ptype, T_RCON);
    }

    #[test]
    fn join_packets() {
        assert_eq!(digital(0, 350, false).encode(), vec![0x00, 0x03, 0x00, 0x5e, 0x81]);
        assert_eq!(digital(0x05, 422, true).encode(), vec![0x05, 0x03, 0x00, 0xa6, 0x01]);
        assert_eq!(analog(0x0d, &[(319, -200)]).encode(), vec![0x0d, 0x05, 0x14, 0x01, 0x3f, 0xff, 0x38]);
    }

    #[test]
    fn digital_join_decode() {
        let p = Packet::new(0x10, T_DIGITAL, &[0x05, 0x00, 0x06, 0x80]);
        assert_eq!(p.digital_joins(), vec![(5, true), (6, false)]);
    }
}
