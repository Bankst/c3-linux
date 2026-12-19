// SPDX-License-Identifier: GPL-2.0-or-later
//! The s3-cp3 I/O processor of the CP3 family (CP3N, also CP3, PRO3, AV3 and
//! the 4-Series CP4): USB 14be:0019, firmware 1.3177.00007, FPGA 10.
//!
//! Pipe 2 (peripherals), plain packets [ID][LEN][TYPE][payload]:
//!   slot map (sent first, until then every ID reaches the relays):
//!     Cresnet ID 1, versiports 4, relays 5, IR outputs 6 (also control)
//!   relays: ID 5, digital join n (0-7), on = closed
//!   versiports: ID 4, mode = analog join 0x80+n (0 din, 1 dout, 2 ain),
//!     output = digital join n, pull-up = digital join 0x20+n (on = off),
//!     reports = digital / analog join 0x60+n
//!   IR outputs: ID 6, type 0x16, port 0-7 (the IR code format of the DMPS3)
//!   heartbeat: ID 6 type 0x18 sub 7 (config 00 <s>, beat 01, ack 02)
//!   console: ID 6 type 0x1F [00 "LINE\r"], reply type 0x1F [00 text]
//! Pipe 1: Cresnet master commands (W0 W1 header, as DMPS3 OUT pipe 3).
//! Pipe 3 (IN only): log lines [02][LEN][3E][01][level][text].

use crate::cresnet::Packet;

pub const ID_CTL: u8 = 0xFF;
pub const ID_VERSIPORT: u8 = 0x04;
pub const ID_RELAY: u8 = 0x05;
pub const ID_IR: u8 = 0x06;
pub const T_IOP: u8 = 0x18;
pub const T_LOG: u8 = 0x3E;
pub const HEARTBEAT_S: u64 = 30;
pub const HEARTBEAT_TIMEOUT_S: u8 = 60;
pub const RELAYS: u8 = 8;
pub const VERSIPORTS: u8 = 8;
pub const IR_PORTS: u8 = 8;

/// Program status 1: "a program runs" (Node-RED). With status 0 the IOP
/// sends no input reports: the versiports report nothing (tested on the
/// CP3N 2026-12-20). With 1 it reports all versiports at once, then each
/// change.
pub fn program_status() -> Packet {
    Packet::new(ID_CTL, T_IOP, &[0x12, 0x01])
}

/// The slot map of the stock CP3N registry: Cresnet 1, versiports 4,
/// relays 5, IR outputs 6.
pub fn slot_map() -> Packet {
    Packet::new(ID_CTL, T_IOP, &[0x10, 0x01, 0x01, 0x00, 0x04, 0x04, 0x00, 0x06, 0x05, 0x00, 0x0A, 0x06, 0x00])
}

/// The IOP answers the slot map with 02 04 18 11 <ptype> 00.
pub fn is_slot_map_reply(p: &Packet) -> bool {
    p.ptype == T_IOP && p.payload.first() == Some(&0x11)
}

pub fn heartbeat_config(timeout_s: u8) -> Packet {
    Packet::new(ID_IR, T_IOP, &[0x07, 0x00, timeout_s])
}

pub fn heartbeat() -> Packet {
    Packet::new(ID_IR, T_IOP, &[0x07, 0x01])
}

pub fn is_heartbeat_ack(p: &Packet) -> bool {
    p.ptype == T_IOP && p.payload.len() >= 2 && p.payload[0] == 0x07 && p.payload[1] == 0x02
}

/// A digital join packet (type 0x00): [lo][hi | 0x80 when off].
fn digital(id: u8, join: u16, on: bool) -> Packet {
    let hi = ((join >> 8) as u8 & 0x7f) | if on { 0 } else { 0x80 };
    Packet::new(id, 0x00, &[join as u8, hi])
}

/// An analog join packet (type 0x14): [join16 BE][value16 BE].
fn analog(id: u8, join: u16, v: u16) -> Packet {
    let mut d = join.to_be_bytes().to_vec();
    d.extend(v.to_be_bytes());
    Packet::new(id, 0x14, &d)
}

/// Relay n (1-8) closed or open.
pub fn relay(n: u8, closed: bool) -> Result<Packet, String> {
    if !(1..=RELAYS).contains(&n) {
        return Err(format!("relay {}: 1-{}", n, RELAYS));
    }
    Ok(digital(ID_RELAY, (n - 1) as u16, closed))
}

fn vp(n: u8) -> Result<u16, String> {
    if !(1..=VERSIPORTS).contains(&n) {
        return Err(format!("versiport {}: 1-{}", n, VERSIPORTS));
    }
    Ok((n - 1) as u16)
}

/// Versiport n (1-8) mode: "din" (digital in), "dout" (digital out), "ain" (analog in).
pub fn versiport_mode(n: u8, mode: &str) -> Result<Packet, String> {
    let m = match mode {
        "din" => 0,
        "dout" => 1,
        "ain" => 2,
        _ => return Err(format!("mode {:?}: din, dout or ain", mode)),
    };
    Ok(analog(ID_VERSIPORT, 0x80 + vp(n)?, m))
}

/// Versiport n output (mode dout).
pub fn versiport_out(n: u8, on: bool) -> Result<Packet, String> {
    Ok(digital(ID_VERSIPORT, vp(n)?, on))
}

/// Versiport n pull-up (the join is "pull-up off").
pub fn versiport_pullup(n: u8, on: bool) -> Result<Packet, String> {
    Ok(digital(ID_VERSIPORT, 0x20 + vp(n)?, !on))
}

/// A join of the versiport setup: mode (analog 0x80 + n), hysteresis
/// (analog 0x40 + n) or pull-up (digital 0x20 + n). The IOP forgets them
/// at a restart, so c3hwd sets them again.
pub fn is_setup_join(id: u8, analog: bool, join: u16) -> bool {
    let n = VERSIPORTS as u16;
    id == ID_VERSIPORT
        && if analog {
            (0x80..0x80 + n).contains(&join) || (0x40..0x40 + n).contains(&join)
        } else {
            (0x20..0x20 + n).contains(&join)
        }
}

/// The versiport number (1-8) of a report join (0x60 + n), if it is one.
pub fn versiport_of_report(join: u16) -> Option<u8> {
    (0x60..0x60 + VERSIPORTS as u16).contains(&join).then(|| (join - 0x60 + 1) as u8)
}

/// A console line to the IOP (for example "VERSION").
pub fn console(line: &str) -> Packet {
    let mut d = vec![0x00];
    d.extend(line.trim_end().as_bytes());
    d.push(b'\r');
    Packet::new(ID_IR, crate::cresnet::T_RCON, &d)
}

/// A log line from pipe 3: (level, text).
pub fn log_line(p: &Packet) -> Option<(u8, String)> {
    if p.ptype != T_LOG || p.payload.len() < 2 {
        return None;
    }
    Some((p.payload[1], String::from_utf8_lossy(&p.payload[2..]).trim_end().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes() {
        assert_eq!(program_status().encode(), vec![0xFF, 0x03, 0x18, 0x12, 0x01]);
        assert_eq!(
            slot_map().encode(),
            vec![0xFF, 0x0E, 0x18, 0x10, 0x01, 0x01, 0x00, 0x04, 0x04, 0x00, 0x06, 0x05, 0x00, 0x0A, 0x06, 0x00]
        );
        assert_eq!(heartbeat_config(60).encode(), vec![0x06, 0x04, 0x18, 0x07, 0x00, 0x3C]);
        assert_eq!(heartbeat().encode(), vec![0x06, 0x03, 0x18, 0x07, 0x01]);
        assert_eq!(relay(1, true).unwrap().encode(), vec![0x05, 0x03, 0x00, 0x00, 0x00]);
        assert_eq!(relay(1, false).unwrap().encode(), vec![0x05, 0x03, 0x00, 0x00, 0x80]);
        assert_eq!(versiport_mode(1, "ain").unwrap().encode(), vec![0x04, 0x05, 0x14, 0x00, 0x80, 0x00, 0x02]);
        assert_eq!(console("VERSION").encode(), b"\x06\x0A\x1F\x00VERSION\r".to_vec());
        assert!(relay(9, true).is_err());
        assert_eq!(versiport_of_report(0x63), Some(4));
    }
}
