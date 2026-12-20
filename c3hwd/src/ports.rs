// SPDX-License-Identifier: GPL-2.0-or-later
//! COM port, IR output and IR input on the OUT MCU, pipe 2. One packet per
//! bulk transfer.
//!   ID 0x10 COM: type 0x12 comspec, type 0x15 data both ways, digital join
//!               0 = RTS (host) / CTS (MCU, when reported)
//!   ID 0x11 IR out: type 0x16 `PORT SUB ...` (0 play, 1 stop, 3 serial)
//!   ID 0x13 IR in: type 0x09 `78 AA CC` press, `00 00 00` release. The
//!               c3-linux IR controller firmware also sends `79 PP FL NB
//!               A1 A0 C1 C0 V...` for other protocols (ir_report).

use crate::cresnet::Packet;
use serde_json::{json, Value};
use std::time::Duration;

pub const ID_COM: u8 = 0x10;
pub const ID_IR_OUT: u8 = 0x11;
pub const ID_IR_IN: u8 = 0x13;
pub const PIPE: u8 = 2;
const T_COMSPEC: u8 = 0x12;
const T_DATA: u8 = 0x15;
const T_IR: u8 = 0x16;
const T_IR_IN: u8 = 0x09;
/// Data bytes per COM packet (LEN = n + 4 must fit in one byte).
const COM_CHUNK: usize = 200;
/// An IR output: the Cresnet ID of the IR device and the port on it.
#[derive(Clone, Copy, Debug)]
pub struct IrTarget {
    pub id: u8,
    pub port: u8,
}

/// DMPS3: the one IR OUT port of the OUT MCU.
pub const DMPS3_IR: IrTarget = IrTarget { id: ID_IR_OUT, port: 0 };
// CP3N (and other units with the s3-cp3 I/O processor): IR OUT 1-8 = ID 6
// (iop::ID_IR), ports 0-7.

fn baud_code(baud: u64) -> Result<u8, String> {
    Ok(match baud {
        300 => 0x00,
        600 => 0x01,
        1200 => 0x02,
        2400 => 0x03,
        4800 => 0x04,
        9600 => 0x05,
        19200 => 0x06,
        38400 => 0x07,
        1800 => 0x80,
        3600 => 0x81,
        7200 => 0x82,
        14400 => 0x83,
        28800 => 0x84,
        57600 => 0x85,
        115200 => 0x86,
        _ => return Err(format!("unsupported baud rate {}", baud)),
    })
}

/// The comspec word (low byte, high byte) from a request:
/// baud, parity (none|even|odd), data_bits (7|8), stop_bits (1|2),
/// handshake (none|rtscts|cts|rts|xonxoff|xon_tx|xon_rx), report_cts.
pub fn comspec(req: &Value) -> Result<(u8, u8), String> {
    let mut lo = baud_code(req["baud"].as_u64().unwrap_or(9600))?;
    lo |= match req["parity"].as_str().unwrap_or("none") {
        "none" => 0x00,
        "even" => 0x08,
        "odd" => 0x18,
        p => return Err(format!("parity {:?}: none, even or odd", p)),
    };
    match req["data_bits"].as_u64().unwrap_or(8) {
        8 => lo |= 0x20,
        7 => {}
        d => return Err(format!("data_bits {}: 7 or 8", d)),
    }
    match req["stop_bits"].as_u64().unwrap_or(1) {
        1 => {}
        2 => lo |= 0x40,
        s => return Err(format!("stop_bits {}: 1 or 2", s)),
    }
    let mut hi = match req["handshake"].as_str().unwrap_or("none") {
        "none" => 0x00,
        "rtscts" => 0x06,
        "cts" => 0x02,
        "rts" => 0x04,
        "xonxoff" => 0x18,
        "xon_tx" => 0x08,
        "xon_rx" => 0x10,
        h => return Err(format!("handshake {:?}", h)),
    };
    if req["report_cts"].as_bool().unwrap_or(false) {
        hi |= 0x40;
    }
    Ok((lo, hi))
}

pub fn com_config(req: &Value) -> Result<Packet, String> {
    let (lo, hi) = comspec(req)?;
    let pace = req["pace"].as_u64().unwrap_or(0).min(32) as u8;
    Ok(Packet::new(ID_COM, T_COMSPEC, &[0x80, 0x00, lo, hi, pace, 0x00]))
}

/// The bytes of a request: "text" (UTF-8) or "hex".
pub fn bytes(req: &Value) -> Result<Vec<u8>, String> {
    if let Some(t) = req["text"].as_str() {
        return Ok(t.as_bytes().to_vec());
    }
    let h: String = req["hex"].as_str().ok_or("no text or hex")?.chars().filter(|c| !c.is_whitespace()).collect();
    if h.len() % 2 != 0 || !h.is_ascii() {
        return Err("hex must have an even number of digits".into());
    }
    (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).map_err(|e| e.to_string())).collect()
}

pub fn com_send(data: &[u8]) -> Vec<Packet> {
    data.chunks(COM_CHUNK)
        .map(|c| {
            let mut p = vec![0x00, 0x00, 0x03];
            p.extend_from_slice(c);
            Packet::new(ID_COM, T_DATA, &p)
        })
        .collect()
}

pub fn com_rts(on: bool) -> Packet {
    Packet::new(ID_COM, 0x00, &[0x00, if on { 0x00 } else { 0x80 }])
}

pub fn ir_stop(t: IrTarget) -> Packet {
    Packet::new(t.id, T_IR, &[t.port, 0x01])
}

/// 1-way serial on the IR port (the IR controller reads only the comspec low byte).
pub fn ir_serial(t: IrTarget, req: &Value, data: &[u8]) -> Result<Vec<Packet>, String> {
    let (lo, _) = comspec(req)?;
    Ok(data
        .chunks(200)
        .map(|c| {
            let mut p = vec![t.port, 0x03, 0x00, lo, 0x00];
            p.extend_from_slice(c);
            Packet::new(t.id, T_IR, &p)
        })
        .collect())
}

/// Reduces a list of durations (carrier cycles) to at most 15 table
/// entries by merging the closest values. Gives the table and the index of
/// each duration.
fn quantize(durs: &[u32]) -> (Vec<u32>, Vec<u8>) {
    let mut table: Vec<(u64, u64)> = Vec::new(); // (sum, count) clusters
    let mut sorted: Vec<u32> = durs.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    for d in sorted {
        table.push((d as u64, 1));
    }
    let avg = |c: &(u64, u64)| c.0 as f64 / c.1 as f64;
    while table.len() > 15 {
        let mut best = 0;
        let mut best_r = f64::MAX;
        for i in 0..table.len() - 1 {
            let r = avg(&table[i + 1]) / avg(&table[i]);
            if r < best_r {
                best_r = r;
                best = i;
            }
        }
        let b = table.remove(best + 1);
        table[best].0 += b.0;
        table[best].1 += b.1;
    }
    let vals: Vec<u32> = table.iter().map(|c| avg(c).round() as u32).collect();
    let idx = durs
        .iter()
        .map(|&d| {
            vals.iter()
                .enumerate()
                .min_by(|a, b| ((*a.1 as f64 - d as f64).abs()).partial_cmp(&((*b.1 as f64 - d as f64).abs())).unwrap())
                .map(|(i, _)| i as u8)
                .unwrap_or(0)
        })
        .collect();
    (vals, idx)
}

/// An IR code to play: the play packet and its timing.
///
/// The port plays the header once and then the repeat part until it gets
/// the stop packet, like a held key. After the stop, it finishes the
/// frame and at least `min_repeat` repeats. A new play packet before that
/// cuts the code, and the receiver can read a wrong code.
pub struct IrCode {
    pub packet: Packet,
    /// The header and `min_repeat` repeats: the shortest press.
    pub min_time: Duration,
    /// One repeat frame (the header when there is no repeat part).
    pub frame: Duration,
}

/// An IR play packet from a carrier frequency and mark/space durations in
/// carrier cycles: the header (played once) and the repeat part.
pub fn ir_code(t: IrTarget, freq_hz: f64, header: &[u32], repeat: &[u32], min_repeat: u8) -> Result<IrCode, String> {
    if header.len() % 2 != 0 || repeat.len() % 2 != 0 {
        return Err("mark/space lists must have an even length".into());
    }
    if header.is_empty() && repeat.is_empty() {
        return Err("empty IR code".into());
    }
    if header.len() + repeat.len() > 512 {
        return Err("IR code too long".into());
    }
    let cc = if freq_hz > 0.0 { (4_000_000.0 / freq_hz).round() as u32 } else { 0 };
    if freq_hz > 0.0 && !(0x30..=0xff).contains(&cc) {
        return Err(format!("carrier {} Hz out of range (15.7..83 kHz)", freq_hz));
    }
    let all: Vec<u32> = header.iter().chain(repeat.iter()).map(|&d| d.clamp(1, 65535)).collect();
    let (table, idx) = quantize(&all);
    let mut p = vec![t.port, 0x00, 0x00, 0x00, cc as u8, (header.len() / 2) as u8, (repeat.len() / 2) as u8];
    // A least repeat count of 0 means 4 to the IR controller.
    p.push(((min_repeat.clamp(1, 15)) << 4) | table.len() as u8);
    for t in &table {
        p.extend((*t as u16).to_be_bytes());
    }
    for pair in idx.chunks(2) {
        p.push((pair[0] << 4) | pair[1]);
    }
    if p.len() + 1 > 255 {
        return Err("IR code too long for one packet".into());
    }
    // Durations are carrier cycles, or 0.5 us units with no carrier (the
    // IR controller then uses a 2 MHz time base).
    let secs = |cycles: &[u32]| {
        let n: u32 = cycles.iter().map(|&d| d.clamp(1, 65535)).sum();
        Duration::from_secs_f64(n as f64 / if freq_hz > 0.0 { freq_hz } else { NO_CARRIER_HZ })
    };
    let (head, rep) = (secs(header), secs(repeat));
    let repeats = if repeat.is_empty() { 0 } else { min_repeat.clamp(1, 15) as u32 };
    Ok(IrCode {
        packet: Packet::new(t.id, T_IR, &p),
        min_time: head + rep * repeats,
        frame: if repeat.is_empty() { head } else { rep },
    })
}

/// Pronto hex ("0000 FREQ N1 N2 pairs..."), durations in carrier cycles.
pub fn ir_pronto(t: IrTarget, s: &str, min_repeat: u8) -> Result<IrCode, String> {
    let w: Vec<u32> = s
        .split_whitespace()
        .map(|x| u32::from_str_radix(x, 16).map_err(|e| e.to_string()))
        .collect::<Result<_, _>>()?;
    if w.len() < 4 || w[0] != 0 {
        return Err("only raw Pronto codes (0000 ...) are supported".into());
    }
    let freq = if w[1] > 0 { 4_145_146.0 / w[1] as f64 } else { 0.0 };
    let (n1, n2) = (w[2] as usize * 2, w[3] as usize * 2);
    if w.len() < 4 + n1 + n2 {
        return Err("Pronto code shorter than its burst counts".into());
    }
    ir_code(t, freq, &w[4..4 + n1], &w[4 + n1..4 + n1 + n2], min_repeat)
}

/// The time base of a code with no carrier (CC = 0).
const NO_CARRIER_HZ: f64 = 2_000_000.0;

/// Durations in microseconds (mark, space, ...).
pub fn ir_us(t: IrTarget, freq_hz: f64, header_us: &[f64], repeat_us: &[f64], min_repeat: u8) -> Result<IrCode, String> {
    let f = if freq_hz > 0.0 { freq_hz } else { NO_CARRIER_HZ };
    let cyc = |v: &[f64]| v.iter().map(|&u| (u * f / 1e6).round().max(1.0) as u32).collect::<Vec<_>>();
    ir_code(t, freq_hz, &cyc(header_us), &cyc(repeat_us), min_repeat)
}

/// An event for a packet from pipe 2 of the OUT MCU, if it is COM data or IR in.
pub fn event(p: &Packet) -> Option<Value> {
    match (p.id, p.ptype) {
        (ID_COM, T_DATA) if p.payload.len() >= 3 => {
            let d = &p.payload[3..];
            Some(json!({"ev": "com_rx", "port": 1, "hex": crate::state::hex(d), "text": String::from_utf8_lossy(d)}))
        }
        (ID_COM, 0x00 | 0x0E) if p.payload.len() >= 2 && p.payload[0] == 0 && p.payload[1] & 0x7f == 0 => {
            Some(json!({"ev": "com_cts", "port": 1, "on": p.payload[1] & 0x80 == 0}))
        }
        (ID_IR_IN, T_IR_IN) if p.payload.len() >= 8 && p.payload[0] == 0x79 => ir_report(&p.payload),
        (ID_IR_IN, T_IR_IN) if p.payload.len() >= 4 && p.payload[0] == 0x7A => {
            // c3-linux IR controller firmware, raw mode: one part of a frame
            let times: Vec<u16> = p.payload[4..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            Some(json!({"ev": "ir_raw", "seq": p.payload[1], "part": p.payload[2], "last": p.payload[3] & 1 != 0, "times": times}))
        }
        (ID_IR_IN, T_IR_IN) if p.payload.len() >= 2 && p.payload[0] == 0x7F => {
            // c3-linux IR controller firmware: the reply to an irc command
            let data = &p.payload[2..];
            let mut ev = json!({"ev": "irc", "sub": p.payload[1], "data": crate::state::hex(data), "text": String::from_utf8_lossy(data)});
            if p.payload[1] == crate::ircfw::SUB_STATUS {
                if let Some(st) = crate::ircfw::status(data) {
                    ev["status"] = st;
                }
            }
            Some(ev)
        }
        (ID_IR_IN, T_IR_IN) if p.payload.len() >= 3 => {
            let (aa, cc) = (p.payload[1] as u16, p.payload[2] as u16);
            if p.payload[0] == 0 {
                return Some(json!({"ev": "ir_in", "press": false}));
            }
            let v = ((aa & 3) << 6) | (((aa >> 3) & 7) << 8) | (cc & 3) | (((cc >> 3) & 7) << 2) | (((cc >> 7) & 1) << 5);
            Some(json!({"ev": "ir_in", "press": true, "protocol": "rc5", "code": v, "address": v >> 6, "command": v & 0x3f, "raw": crate::state::hex(&p.payload)}))
        }
        _ => None,
    }
}

/// A command to the c3-linux IR controller firmware: type 0x16 with port
/// 0xC3, which the OUT MCU forwards unchanged. The reply comes as an
/// "irc" event.
pub fn irc_command(sub: u8, arg: Option<u8>) -> Packet {
    let d: Vec<u8> = arg.into_iter().collect();
    crate::ircfw::packet(sub, &d)
}

/// A Pronto code from the mark and space times (us) of a learned frame.
/// The receiver gives no carrier, so it uses 38 kHz, the most common. The
/// frame is the repeat part: a press plays it once, a hold repeats it.
pub fn pronto_from_times(times: &[u16]) -> String {
    let freq_word = 0x6Du32; // 4145146 / 38000
    let cycles = |us: u32| ((us as u64 * 38_000 + 500_000) / 1_000_000).clamp(1, 0xFFFF) as u32;
    let mut c: Vec<u32> = times.iter().map(|&t| cycles(t as u32)).collect();
    if c.len() % 2 == 1 {
        // The frame ends with a mark: add the gap to the next frame.
        let frame_us: u32 = times.iter().map(|&t| t as u32).sum();
        c.push(cycles(frame_us.max(25_000).min(65_000)));
    }
    let mut out = format!("0000 {:04X} 0000 {:04X}", freq_word, c.len() / 2);
    for v in c {
        out.push_str(&format!(" {:04X}", v));
    }
    out
}

/// The protocol names of the IR controller firmware (irc-fw irdecode.h).
const IR_PROTOCOLS: [&str; 9] = ["none", "nec", "rc5", "rc6", "sony", "samsung", "jvc", "sharp", "panasonic"];

/// A key report of the c3-linux IR controller firmware: `79 PP FL NB A1
/// A0 C1 C0 V...` (protocol, flags: bit 0 repeat, bit 1 toggle, data
/// bits, address, command, the data bits in send order).
fn ir_report(d: &[u8]) -> Option<Value> {
    let protocol = IR_PROTOCOLS.get(d[1] as usize).copied().unwrap_or("unknown");
    let bits = d[3] as usize;
    let value = &d[8..d.len().min(8 + (bits + 7) / 8)];
    Some(json!({
        "ev": "ir_in",
        "press": true,
        "protocol": protocol,
        "address": u16::from_be_bytes([d[4], d[5]]),
        "command": u16::from_be_bytes([d[6], d[7]]),
        "repeat": d[2] & 1 != 0,
        "toggle": (d[2] >> 1) & 1,
        "bits": bits,
        "code": crate::state::hex(value).to_uppercase(),
        "raw": crate::state::hex(d),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn com_packets() {
        let r = json!({"baud": 9600});
        assert_eq!(com_config(&r).unwrap().encode(), vec![0x10, 0x07, 0x12, 0x80, 0x00, 0x25, 0x00, 0x00, 0x00]);
        let r = json!({"baud": 19200, "parity": "even", "handshake": "rtscts"});
        assert_eq!(com_config(&r).unwrap().encode()[5..7], [0x2e, 0x06]);
        let r = json!({"baud": 38400, "parity": "odd", "data_bits": 7, "stop_bits": 2});
        assert_eq!(com_config(&r).unwrap().encode()[5], 0x5f);
        assert_eq!(com_send(b"hello\r")[0].encode(), vec![0x10, 0x0a, 0x15, 0x00, 0x00, 0x03, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0x0d]);
        assert_eq!(com_rts(false).encode(), vec![0x10, 0x03, 0x00, 0x00, 0x80]);
        let s = ir_serial(DMPS3_IR, &json!({"baud": 9600}), b"hello\r").unwrap();
        assert_eq!(s[0].encode(), vec![0x11, 0x0c, 0x16, 0x00, 0x03, 0x00, 0x25, 0x00, 0x68, 0x65, 0x6c, 0x6c, 0x6f, 0x0d]);
    }

    #[test]
    fn ir_in_decode() {
        // v = address 5, command 0x2a: pack as the IR controller does, then decode
        let v: u16 = (5 << 6) | 0x2a;
        let aa = ((v >> 6) & 3) | (((v >> 8) & 7) << 3);
        let cc = (v & 3) | (((v >> 2) & 7) << 3) | (((v >> 5) & 1) << 7);
        let p = Packet::new(0x13, 0x09, &[0x78, aa as u8, cc as u8]);
        let e = event(&p).unwrap();
        assert_eq!(e["address"], 5);
        assert_eq!(e["command"], 0x2a);
    }

    #[test]
    fn ir_report_decode() {
        // NEC 0x88/0x18 (a Topping power key): 32 bits 11EE18E7
        let p = Packet::new(0x13, 0x09, &[0x79, 1, 0, 32, 0, 0x88, 0, 0x18, 0x11, 0xEE, 0x18, 0xE7]);
        let e = event(&p).unwrap();
        assert_eq!(e["protocol"], "nec");
        assert_eq!(e["address"], 0x88);
        assert_eq!(e["command"], 0x18);
        assert_eq!(e["code"], "11EE18E7");
        assert_eq!(e["repeat"], false);
        // the stock RC5 report and release stay as they were
        let e = event(&Packet::new(0x13, 0x09, &[0x78, 0x09, 0x92])).unwrap();
        assert_eq!((e["protocol"].as_str(), e["address"].as_u64(), e["command"].as_u64()), (Some("rc5"), Some(5), Some(42)));
        assert_eq!(event(&Packet::new(0x13, 0x09, &[0, 0, 0])).unwrap()["press"], false);
    }

    #[test]
    fn irc_firmware_events() {
        let e = event(&Packet::new(0x13, 0x09, &[0x7A, 5, 1, 1, 0x23, 0x28, 0x02, 0x30])).unwrap();
        assert_eq!(e["ev"], "ir_raw");
        assert_eq!(e["times"], json!([9000, 560]));
        assert_eq!(e["last"], true);
        let e = event(&Packet::new(0x13, 0x09, &[0x7F, 0x11, b'c', b'3'])).unwrap();
        assert_eq!((e["ev"].as_str(), e["sub"].as_u64(), e["text"].as_str()), (Some("irc"), Some(0x11), Some("c3")));
        assert_eq!(irc_command(0x12, Some(1)).encode(), vec![0x11, 0x04, 0x16, 0xC3, 0x12, 0x01]);
        // a learned NEC start: 9000 us at 38 kHz = 342 cycles
        let p = pronto_from_times(&[9000, 4500, 560]);
        assert!(p.starts_with("0000 006D 0000 0002 0156 00AB 0015 "));
        assert!(ir_pronto(DMPS3_IR, &p, 1).is_ok());
    }

    #[test]
    fn ir_nec_example() {
        // the constructed NEC example of PORTS-PROTOCOL.md 3.3 has 7 table entries
        let p = ir_code(DMPS3_IR, 38_095.0, &[343, 171], &[21, 64, 21, 21], 1).unwrap();
        assert_eq!(p.packet.encode()[7], 105); // 4 MHz / 38095 Hz
    }

    #[test]
    fn ir_timing() {
        // RC5 at 36 kHz: no header, one frame of 4096 cycles (113.8 ms)
        let rc5 = "0000 0073 0000 0002 0020 0020 0020 0FA0";
        let c = ir_pronto(DMPS3_IR, rc5, 1).unwrap();
        assert_eq!(c.frame.as_millis(), 113);
        assert_eq!(c.min_time, c.frame);
        let c = ir_pronto(DMPS3_IR, rc5, 5).unwrap();
        assert_eq!(c.min_time.as_millis(), 568);
    }
}
