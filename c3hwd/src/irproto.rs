// SPDX-License-Identifier: GPL-2.0-or-later
//! Short forms of IR codes for the common protocols, as an alternative
//! to raw Pronto hex:
//!
//!   nec:11EE18E7        32 bits in send order (as IRremoteESP8266 and
//!                       Tasmota show "Data")
//!   nec:0x88,0x18       address and command (LSB-first values, as most
//!                       code lists give them). An address above 0xFF is
//!                       an extended NEC address of 16 bits.
//!   rc5:5,42            address 0-31, command 0-127
//!   sony:1,21[,bits]    SIRC with 12, 15 or 20 bits (default: 12, or 15
//!                       for an address above 31)
//!   samsung:7,2         Samsung32: address and command
//!
//! Numbers are decimal or hex with 0x. The nec form with one value is
//! always hex. The result is mark/space times in microseconds: a header
//! that plays once and a repeat part (ports::ir_us).

pub struct IrTiming {
    pub freq: f64,
    pub header_us: Vec<f64>,
    pub repeat_us: Vec<f64>,
    /// The least number of repeats for a press (SIRC needs 3 frames).
    pub min_repeat: u8,
}

/// Mark/space times, with helpers that keep the list in mark, space order.
struct Pulses(Vec<f64>);

impl Pulses {
    fn new() -> Pulses {
        Pulses(Vec::new())
    }

    fn pair(&mut self, mark: f64, space: f64) {
        self.0.push(mark);
        self.0.push(space);
    }

    /// A last mark, then a space that ends the frame at `period` µs.
    fn end(mut self, mark: f64, period: f64) -> Vec<f64> {
        let used: f64 = self.0.iter().sum::<f64>() + mark;
        self.pair(mark, (period - used).max(mark));
        self.0
    }

    /// Lengthens the last space so that the frame lasts `period` µs.
    fn pad(mut self, period: f64) -> Vec<f64> {
        let used: f64 = self.0.iter().sum();
        if let Some(last) = self.0.last_mut() {
            *last += (period - used).max(0.0);
        }
        self.0
    }
}

/// Parses "nec:..." and the other short forms. `toggle` is the RC5
/// toggle bit (the caller flips it for each new press).
pub fn encode(code: &str, toggle: bool) -> Result<IrTiming, String> {
    let (proto, args) = code
        .split_once(':')
        .ok_or_else(|| format!("IR code {:?}: no protocol (nec:, rc5:, sony:, samsung:)", code))?;
    let args: Vec<&str> = args.split(',').map(str::trim).collect();
    match proto.trim().to_ascii_lowercase().as_str() {
        "nec" => nec(&args),
        "rc5" => rc5(&args, toggle),
        "sony" => sony(&args),
        "samsung" => samsung(&args),
        p => Err(format!("IR protocol {:?}: use nec, rc5, sony or samsung", p)),
    }
}

fn number(s: &str, max: u32, what: &str) -> Result<u32, String> {
    let v = match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16),
        None => s.parse(),
    }
    .map_err(|_| format!("{} {:?}: not a number", what, s))?;
    if v > max {
        return Err(format!("{} {}: more than {}", what, v, max));
    }
    Ok(v)
}

/// The bytes of an address and command, in send order, LSB first each.
fn nec_bits(args: &[&str]) -> Result<u32, String> {
    match args {
        [raw] => {
            let h = raw.trim_start_matches("0x").trim_start_matches("0X");
            u32::from_str_radix(h, 16).map_err(|_| format!("NEC code {:?}: not 32-bit hex", raw))
        }
        [a, c] => {
            let a = number(a, 0xFFFF, "NEC address")?;
            let c = number(c, 0xFF, "NEC command")?;
            let (lo, hi) = if a > 0xFF { (a & 0xFF, a >> 8) } else { (a, !a & 0xFF) };
            let bytes = [lo, hi, c, !c & 0xFF];
            // Send order is LSB first per byte. The 32-bit value of the
            // raw form is MSB first, so reverse the bits of each byte.
            Ok(bytes.iter().fold(0, |v, &b| (v << 8) | (b as u8).reverse_bits() as u32))
        }
        _ => Err("nec: one 32-bit hex value, or address,command".into()),
    }
}

fn nec(args: &[&str]) -> Result<IrTiming, String> {
    const T: f64 = 562.5;
    let v = nec_bits(args)?;
    let mut p = Pulses::new();
    p.pair(9000.0, 4500.0);
    for i in (0..32).rev() {
        p.pair(T, if (v >> i) & 1 == 1 { 3.0 * T } else { T });
    }
    let mut r = Pulses::new();
    r.pair(9000.0, 2250.0);
    Ok(IrTiming {
        freq: 38000.0,
        header_us: p.end(T, 108000.0),
        repeat_us: r.end(T, 108000.0),
        min_repeat: 1,
    })
}

fn rc5(args: &[&str], toggle: bool) -> Result<IrTiming, String> {
    let [a, c] = args else {
        return Err("rc5: address,command".into());
    };
    let a = number(a, 31, "RC5 address")?;
    let c = number(c, 127, "RC5 command")?;
    // S1, S2 (the inverted bit 6 of the command), toggle, 5 address bits,
    // 6 command bits, MSB first. A 1 is space then mark, a 0 mark then space.
    let mut bits = vec![true, c & 0x40 == 0, toggle];
    bits.extend((0..5).rev().map(|i| (a >> i) & 1 == 1));
    bits.extend((0..6).rev().map(|i| (c >> i) & 1 == 1));
    let half = 1_000_000.0 * 32.0 / 36000.0;
    let mut levels: Vec<bool> = bits.iter().flat_map(|&b| [!b, b]).collect();
    levels.remove(0); // the frame starts with the mark of S1
    let mut times: Vec<f64> = Vec::new();
    let mut last = None;
    for l in levels {
        if last == Some(l) {
            *times.last_mut().unwrap() += half;
        } else {
            times.push(half);
            last = Some(l);
        }
    }
    if times.len() % 2 == 1 {
        times.push(0.0); // the frame ends with a mark: the gap follows
    }
    let frame = Pulses(times).pad(1_000_000.0 * 4096.0 / 36000.0);
    Ok(IrTiming { freq: 36000.0, header_us: Vec::new(), repeat_us: frame, min_repeat: 1 })
}

fn sony(args: &[&str]) -> Result<IrTiming, String> {
    let (a, c, bits) = match args {
        [a, c] => (*a, *c, None),
        [a, c, b] => (*a, *c, Some(*b)),
        _ => return Err("sony: address,command[,12|15|20]".into()),
    };
    let a = number(a, 0x1FFF, "Sony address")?;
    let c = number(c, 127, "Sony command")?;
    let bits = match bits {
        Some(b) => number(b, 20, "Sony bits")?,
        None if a > 31 => 15,
        None => 12,
    };
    let abits = match bits {
        12 => 5,
        15 => 8,
        20 => 13,
        _ => return Err("Sony bits: 12, 15 or 20".into()),
    };
    if a >> abits != 0 {
        return Err(format!("Sony address {}: too big for {} bits", a, bits));
    }
    let word = c | (a << 7);
    let mut p = Pulses::new();
    p.pair(2400.0, 600.0);
    for i in 0..bits {
        p.pair(if (word >> i) & 1 == 1 { 1200.0 } else { 600.0 }, 600.0);
    }
    // A receiver needs the frame at least 3 times.
    Ok(IrTiming { freq: 40000.0, header_us: Vec::new(), repeat_us: p.pad(45000.0), min_repeat: 3 })
}

fn samsung(args: &[&str]) -> Result<IrTiming, String> {
    let [a, c] = args else {
        return Err("samsung: address,command".into());
    };
    let a = number(a, 0xFF, "Samsung address")?;
    let c = number(c, 0xFF, "Samsung command")?;
    let mut p = Pulses::new();
    p.pair(4500.0, 4500.0);
    for byte in [a, a, c, !c & 0xFF] {
        for i in 0..8 {
            p.pair(560.0, if (byte >> i) & 1 == 1 { 1690.0 } else { 560.0 });
        }
    }
    Ok(IrTiming { freq: 38000.0, header_us: Vec::new(), repeat_us: p.end(560.0, 108000.0), min_repeat: 1 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::{self, DMPS3_IR};

    fn packet(code: &str, toggle: bool) -> String {
        let t = encode(code, toggle).unwrap();
        let c = ports::ir_us(DMPS3_IR, t.freq, &t.header_us, &t.repeat_us, t.min_repeat).unwrap();
        crate::state::hex(&c.packet.encode())
    }

    #[test]
    fn nec_matches_the_tested_code() {
        // The packet that switched a Topping (RC-15A power) on 2026-12-20.
        let tested = concat!(
            "113b16000000006922021700150040005600ab015605ee0e47",
            "430000000100000001010101000101010000000001010000",
            "000101010000010101054206"
        );
        assert_eq!(packet("nec:11EE18E7", false), tested);
        assert_eq!(packet("nec:0x11ee18e7", false), tested);
        // The same code as address and command (post #14: 0x8877, 0x18)
        assert_eq!(packet("nec:0x88,0x18", false), tested);
        assert_eq!(packet("nec:0x7788,0x18", false), tested);
    }

    #[test]
    fn rc5_matches_the_tested_code() {
        // Address 0, command 12, toggle 1: received by the DMPS3 IR window.
        let tested = "111b16000000006f000c13002000400cc0000010000000000001001002";
        assert_eq!(packet("rc5:0,12", true), tested);
        // A frame lasts 4096 carrier cycles at 36 kHz.
        let t = encode("rc5:5,42", false).unwrap();
        assert!((t.repeat_us.iter().sum::<f64>() - 113_777.8).abs() < 1.0);
        assert_eq!(t.repeat_us.len() % 2, 0);
    }

    #[test]
    fn sony_and_samsung_frames() {
        let t = encode("sony:1,21", false).unwrap();
        assert_eq!(t.repeat_us.len(), 2 + 2 * 12);
        assert_eq!(t.repeat_us[2], 1200.0); // command 21 = 0b10101, LSB first
        assert_eq!(t.repeat_us.iter().sum::<f64>(), 45000.0);
        assert_eq!(t.min_repeat, 3);
        assert_eq!(encode("sony:100,1", false).unwrap().repeat_us.len(), 2 + 2 * 15);
        let t = encode("samsung:7,2", false).unwrap();
        assert_eq!(t.repeat_us.len(), 2 + 2 * 32 + 2);
        assert_eq!(t.repeat_us.iter().sum::<f64>(), 108000.0);
    }

    #[test]
    fn errors() {
        assert!(encode("11EE18E7", false).is_err());
        assert!(encode("rc5:32,1", false).is_err());
        assert!(encode("sony:1,1,14", false).is_err());
        assert!(encode("jvc:1,1", false).is_err());
    }
}
