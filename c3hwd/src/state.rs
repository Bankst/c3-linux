// SPDX-License-Identifier: GPL-2.0-or-later
//! The join state that the MCUs report, and the events for API clients.

use crate::cresnet::{self, Packet};
use crate::link::Role;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The state of one Cresnet ID on one pipe of one MCU.
#[derive(Default, Serialize)]
pub struct IdState {
    pub digital: BTreeMap<u16, bool>,
    pub analog: BTreeMap<u16, u16>,
    /// Serial (type 0x15) values: the join (2 bytes, hex) as the key, then
    /// "03" and the whole string as hex. The MCU sends long strings in
    /// chunks: flag 1 = first, 0 = middle, 2 = last, 3 = whole.
    pub serial: BTreeMap<String, String>,
    /// Chunks of a string that is not complete yet.
    #[serde(skip)]
    partial: BTreeMap<String, Vec<u8>>,
    /// Other packet types: the last payload (hex) per type.
    pub other: BTreeMap<String, String>,
}

#[derive(Default)]
pub struct State {
    /// Key: "<mcu>/<pipe>/<id hex>".
    pub ids: BTreeMap<String, IdState>,
    pub links: BTreeMap<String, String>,
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

impl State {
    /// Applies one packet and returns the events for the API clients.
    pub fn apply(&mut self, role: Role, pipe: u8, p: &Packet) -> Vec<Value> {
        let key = format!("{}/{}/{:02x}", role.name(), pipe, p.id);
        let s = self.ids.entry(key).or_default();
        let base = json!({"mcu": role.name(), "pipe": pipe, "id": p.id});
        let mut ev = Vec::new();
        let with = |mut v: Value, extra: Value| {
            if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
                for (k, x) in e {
                    o.insert(k.clone(), x.clone());
                }
            }
            v
        };
        match p.ptype {
            cresnet::T_DIGITAL | cresnet::T_DIGITAL_ALT if !p.payload.is_empty() => {
                for (j, on) in p.digital_joins() {
                    if s.digital.insert(j, on) != Some(on) {
                        ev.push(with(base.clone(), json!({"ev": "digital", "join": j, "value": on})));
                    }
                }
            }
            cresnet::T_ANALOG_ALT => {
                for (j, v) in p.analog_joins() {
                    if s.analog.insert(j, v) != Some(v) {
                        ev.push(with(base.clone(), json!({"ev": "analog", "join": j, "value": v})));
                    }
                }
            }
            cresnet::T_SERIAL if p.payload.len() >= 3 => {
                let k = hex(&p.payload[..2]);
                let flag = p.payload[2];
                let chunk = &p.payload[3..];
                let buf = s.partial.entry(k.clone()).or_default();
                if flag & 1 != 0 {
                    buf.clear();
                }
                buf.extend_from_slice(chunk);
                if flag & 2 == 0 {
                    return ev;
                }
                let whole = s.partial.remove(&k).unwrap_or_default();
                let mut d = String::from("03");
                d.push_str(&hex(&whole));
                let text: String = whole.iter().map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' }).collect();
                if s.serial.insert(k.clone(), d.clone()).as_ref() != Some(&d) {
                    ev.push(with(base.clone(), json!({"ev": "serial", "key": k, "data": d, "text": text})));
                }
            }
            cresnet::T_RCON => {}
            t => {
                let d = hex(&p.payload);
                s.other.insert(format!("{:02x}", t), d.clone());
                ev.push(with(base.clone(), json!({"ev": "packet", "type": t, "data": d})));
            }
        }
        ev
    }

    pub fn to_json(&self) -> Value {
        json!({"links": self.links, "ids": self.ids})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_chunks() {
        let mut st = State::default();
        let pk = |flag: u8, data: &[u8]| {
            let mut d = vec![0x00, 0xce, flag];
            d.extend_from_slice(data);
            Packet::new(0x05, cresnet::T_SERIAL, &d)
        };
        assert!(st.apply(Role::In, 1, &pk(1, b"ab")).is_empty());
        assert!(st.apply(Role::In, 1, &pk(0, b"cd")).is_empty());
        let ev = st.apply(Role::In, 1, &pk(2, b"ef"));
        assert_eq!(ev[0]["data"], "03616263646566");
        assert_eq!(ev[0]["text"], "abcdef");
        let ev = st.apply(Role::In, 1, &pk(3, b"x"));
        assert_eq!(ev[0]["data"], "0378");
    }
}
