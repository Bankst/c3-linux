// SPDX-License-Identifier: GPL-2.0-or-later
//! Named signals: tables (TSV, rootfs/joinmap*.tsv of the repository,
//! installed in /usr/local/share/c3hwd) map names such as
//! "input.5.sync_detected" or "out.analog.master_volume" to MCU joins.
//!
//! c3hwd loads joinmap.tsv (rows for every board, if the file is there),
//! then joinmap-<profile>.tsv for each profile of the board (board.rs),
//! from the family (joinmap-dmps3.tsv) to the model, first from
//! /usr/local/share/c3hwd, then from /etc/c3hwd (local files), then
//! /etc/c3hwd/joinmap.tsv. So a board gets only the signals of its family
//! and model. A row replaces the row of a lower layer with the same name.
//! Each file has its own header line.
//!
//! Columns (table v2): name mcu pipe id kind join_ctl join_fb ctl_mode
//! type unit factor values min max idle confidence note alias offset.
//! alias: old names of the signal (comma-separated). get and set take
//! them, so a flow with an old name still works after a rename. Events
//! and names give the current name.
//! mcu: in or out (the DMPS3 MCUs) or iop (the I/O processor of the CP3
//! family). kind: digital, analog, serial, or knob (the knob packet of the
//! DMPS3 front panel, no join). ctl_mode: "value" (write the value), "pulse"
//! (digital on, then off), "level" (digital as given), "pair:<on>/<off>"
//! (true pulses <on>, false pulses <off>).
//! type: how c3hwd gives the value to clients and takes it from them:
//!   bool, bool_inv (wire 1 = false), uint, int (signed 16-bit), enum
//!   (values "wire=name,..."), text, bytes (hex), clicks (the knob: the
//!   steps times the factor, whole clicks only).
//! The value is the wire value less the offset, times the factor, in the
//! unit (the offset is 0 when the column is empty). min, max and
//! idle are wire values. A table with the column "scale" of table v1 and
//! no "type" still loads: the type then comes from the kind and the scale.

use crate::link::Role;
use serde_json::{json, Value};
use std::collections::HashMap;

pub const DIR: &str = "/usr/local/share/c3hwd";
pub const LOCAL_DIR: &str = "/etc/c3hwd";

/// The files of the table, lowest layer first. profiles: most specific
/// first, as board::profiles() gives them.
pub fn layer_paths(dir: &str, local: &str, profiles: &[String]) -> Vec<String> {
    let mut v = vec![format!("{}/joinmap.tsv", dir)];
    for p in profiles.iter().rev() {
        v.push(format!("{}/joinmap-{}.tsv", dir, p));
        v.push(format!("{}/joinmap-{}.tsv", local, p));
    }
    v.push(format!("{}/joinmap.tsv", local));
    v
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Digital,
    Analog,
    Serial,
    Knob,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Type {
    Bool,
    BoolInv,
    Uint,
    Int,
    Enum,
    Text,
    Bytes,
    Clicks,
}

impl Type {
    fn parse(s: &str) -> Option<Type> {
        Some(match s {
            "bool" => Type::Bool,
            "bool_inv" => Type::BoolInv,
            "uint" => Type::Uint,
            "int" => Type::Int,
            "enum" => Type::Enum,
            "text" => Type::Text,
            "bytes" => Type::Bytes,
            "clicks" => Type::Clicks,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Type::Bool => "bool",
            Type::BoolInv => "bool_inv",
            Type::Uint => "uint",
            Type::Int => "int",
            Type::Enum => "enum",
            Type::Text => "text",
            Type::Bytes => "bytes",
            Type::Clicks => "clicks",
        }
    }

    /// The type of a table v1 row, from its kind and its scale text.
    fn from_v1(kind: &Kind, scale: &str, min: Option<i64>) -> Type {
        match kind {
            Kind::Digital if scale.starts_with("invert") => Type::BoolInv,
            Kind::Digital => Type::Bool,
            Kind::Analog if min.is_some_and(|m| m < 0) || scale.contains("signed") => Type::Int,
            Kind::Analog => Type::Uint,
            Kind::Serial if scale.starts_with("raw") => Type::Bytes,
            Kind::Serial => Type::Text,
            Kind::Knob => Type::Clicks,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Signal {
    pub name: String,
    pub role: Role,
    pub pipe: u8,
    pub id: u8,
    pub kind: Kind,
    pub join_ctl: Option<u16>,
    pub join_fb: Option<u16>,
    pub ctl_mode: String,
    pub typ: Type,
    pub unit: String,
    /// The value is the wire value times the factor (1 when empty).
    pub factor: f64,
    /// The wire value of 0 in the unit (0 when empty): value =
    /// (wire - offset) x factor. A DSP level of 0 dB is wire 100.
    pub offset: i64,
    /// enum: (wire value, name)
    pub values: Vec<(i64, String)>,
    pub min: Option<i64>,
    pub max: Option<i64>,
    pub confidence: String,
    pub note: String,
    /// Old names (column "alias").
    pub aliases: Vec<String>,
}

/// Rounds away the float noise of a factor (-200 x 0.1 = -20.000000000000004).
fn tidy(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}

impl Signal {
    /// The digital feedback (and level control) is inverted.
    pub fn inverted(&self) -> bool {
        self.typ == Type::BoolInv
    }

    /// Serial values of this signal are binary (CEC frames, EDID): hex strings.
    pub fn raw(&self) -> bool {
        self.typ == Type::Bytes
    }

    /// The value for clients of a digital or analog wire value.
    pub fn natural(&self, wire: &Value) -> Value {
        match self.typ {
            Type::Bool => wire.clone(),
            Type::BoolInv => wire.as_bool().map(|b| json!(!b)).unwrap_or(Value::Null),
            Type::Uint | Type::Int | Type::Enum => {
                let Some(w) = wire.as_u64() else { return wire.clone() };
                let n = if self.typ == Type::Int { w as u16 as i16 as i64 } else { w as i64 };
                if self.typ == Type::Enum {
                    if let Some((_, name)) = self.values.iter().find(|(v, _)| *v == n) {
                        return json!(name);
                    }
                    return json!(n);
                }
                self.scaled(n)
            }
            _ => wire.clone(),
        }
    }

    /// A wire value in the units of the signal (min and max for clients).
    pub fn scaled(&self, n: i64) -> Value {
        let n = n - self.offset;
        if self.factor == 1.0 {
            json!(n)
        } else {
            json!(tidy(n as f64 * self.factor))
        }
    }

    /// The analog wire value of a client value: a number in the unit, or
    /// for an enum a name or its wire number. Checks min and max.
    pub fn wire_analog(&self, v: &Value) -> Result<i64, String> {
        let w = match (self.typ, v) {
            (Type::Enum, Value::String(s)) => self
                .values
                .iter()
                .find(|(_, n)| n == s)
                .map(|(w, _)| *w)
                .ok_or_else(|| format!("{}: {:?} is not one of {}", self.name, s, self.value_names().join(", ")))?,
            (_, v) => {
                let f = v.as_f64().ok_or_else(|| format!("{}: value must be a number", self.name))?;
                (f / self.factor).round() as i64 + self.offset
            }
        };
        if let (Some(lo), Some(hi)) = (self.min, self.max) {
            if w < lo || w > hi {
                return Err(format!("{}: {} is out of range {}..{}", self.name, v, self.scaled(lo), self.scaled(hi)));
            }
        }
        if !(-32768..=65535).contains(&w) {
            return Err(format!("{}: {} is out of the 16-bit range", self.name, v));
        }
        if self.typ == Type::Uint && w < 0 {
            return Err(format!("{}: {} is negative", self.name, v));
        }
        Ok(w)
    }

    pub fn value_names(&self) -> Vec<String> {
        self.values.iter().map(|(_, n)| n.clone()).collect()
    }

    /// The steps of the knob for one click (factor 0.25: 4 steps).
    pub fn steps_per_click(&self) -> i32 {
        if self.factor > 0.0 {
            (1.0 / self.factor).round().max(1.0) as i32
        } else {
            1
        }
    }

    pub fn settable(&self) -> bool {
        self.join_ctl.is_some() || self.ctl_mode.starts_with("pair:")
    }

    /// The description of the signal for clients ({"cmd":"names"}).
    pub fn meta(&self) -> Value {
        let mut m = json!({"name": self.name, "kind": format!("{:?}", self.kind).to_lowercase(), "type": self.typ.name(),
                           "settable": self.settable(), "readable": self.join_fb.is_some() || self.kind == Kind::Knob,
                           "confidence": self.confidence});
        if !self.unit.is_empty() {
            m["unit"] = json!(self.unit);
        }
        if self.typ == Type::Enum {
            m["values"] = json!(self.value_names());
        } else {
            if let Some(v) = self.min {
                m["min"] = self.scaled(v);
            }
            if let Some(v) = self.max {
                m["max"] = self.scaled(v);
            }
        }
        if !self.note.is_empty() {
            m["note"] = json!(self.note);
        }
        if !self.aliases.is_empty() {
            m["alias"] = json!(self.aliases);
        }
        m
    }
}

/// "0=off,1=on" -> [(0, "off"), (1, "on")]
fn parse_values(s: &str) -> Result<Vec<(i64, String)>, String> {
    s.split(',')
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            let (w, n) = p.split_once('=').ok_or_else(|| format!("value {:?} has no '='", p))?;
            let w = num(w).ok_or_else(|| format!("value {:?}: not a number", p))?;
            let n = n.trim();
            if n.is_empty() || n.parse::<f64>().is_ok() {
                return Err(format!("value {:?}: the name must not be a number", p));
            }
            Ok((w, n.to_string()))
        })
        .collect()
}

#[derive(Default)]
pub struct JoinMap {
    pub signals: Vec<Signal>,
    by_name: HashMap<String, usize>,
    /// (role, pipe, id, kind, feedback join) -> signal index
    by_fb: HashMap<(Role, u8, u8, u8, u16), usize>,
    /// (role, pipe, id, kind, control join) -> signal index, also the two
    /// joins of an on/off pair
    by_ctl: HashMap<(Role, u8, u8, u8, u16), usize>,
}

fn kind_key(k: &Kind) -> u8 {
    match k {
        Kind::Digital => 0,
        Kind::Analog => 1,
        Kind::Serial => 2,
        Kind::Knob => 3,
    }
}

fn num(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    if let Some(h) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
        i64::from_str_radix(h, 16).ok()
    } else {
        s.parse().ok()
    }
}

impl JoinMap {
    /// The table of the board: all layers that exist. Returns the table,
    /// the errors and the files that it loaded.
    pub fn load_layers(profiles: &[String]) -> (JoinMap, Vec<String>, Vec<String>) {
        let mut m = JoinMap::default();
        let mut errors = Vec::new();
        let mut loaded = Vec::new();
        // Each layer is optional: a board with no table has no names.
        for path in layer_paths(DIR, LOCAL_DIR, profiles) {
            if let Ok(text) = std::fs::read_to_string(&path) {
                m.add(&text, &path, &mut errors);
                loaded.push(path);
            }
        }
        (m, errors, loaded)
    }

    /// Adds the rows of one table file. A row replaces a row with the same
    /// name.
    pub fn add(&mut self, text: &str, src: &str, errors: &mut Vec<String>) {
        let m = self;
        let mut lines = text.lines().filter(|l| !l.trim_start().starts_with('#'));
        let header: Vec<&str> = match lines.next() {
            Some(h) => h.split('\t').map(str::trim).collect(),
            None => return,
        };
        let col = |name: &str| header.iter().position(|h| *h == name);
        let (Some(c_name), Some(c_mcu), Some(c_pipe), Some(c_id), Some(c_kind)) =
            (col("name"), col("mcu"), col("pipe"), col("id"), col("kind"))
        else {
            errors.push(format!("{}: missing columns", src));
            return;
        };
        let get = |f: &Vec<&str>, c: Option<usize>| c.and_then(|c| f.get(c)).map(|s| s.trim().to_string()).unwrap_or_default();
        for (n, line) in lines.enumerate() {
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            let name = get(&f, Some(c_name));
            let role = match get(&f, Some(c_mcu)).to_lowercase().as_str() {
                "in" => Role::In,
                "out" => Role::Out,
                "iop" => Role::Iop,
                _ => continue, // host-side logic: no MCU join
            };
            let kind = match get(&f, Some(c_kind)).to_lowercase().as_str() {
                "digital" => Kind::Digital,
                "analog" => Kind::Analog,
                "serial" => Kind::Serial,
                "knob" => Kind::Knob,
                k => {
                    errors.push(format!("{}: line {}: {}: kind {:?}", src, n + 2, name, k));
                    continue;
                }
            };
            let (Some(pipe), Some(id)) = (num(&get(&f, Some(c_pipe))), num(&get(&f, Some(c_id)))) else {
                errors.push(format!("{}: line {}: {}: pipe/id", src, n + 2, name));
                continue;
            };
            let min = num(&get(&f, col("min")));
            let scale = get(&f, col("scale"));
            let typ = match col("type").map(|_| get(&f, col("type"))) {
                Some(t) if !t.is_empty() => match Type::parse(&t) {
                    Some(t) => t,
                    None => {
                        errors.push(format!("{}: line {}: {}: type {:?}", src, n + 2, name, t));
                        continue;
                    }
                },
                _ => Type::from_v1(&kind, &scale, min),
            };
            let factor = match get(&f, col("factor")) {
                t if t.is_empty() => 1.0,
                t => match t.parse::<f64>() {
                    Ok(v) if v > 0.0 => v,
                    _ => {
                        errors.push(format!("{}: line {}: {}: factor {:?}", src, n + 2, name, t));
                        continue;
                    }
                },
            };
            let offset = match get(&f, col("offset")) {
                t if t.is_empty() => 0,
                t => match num(&t) {
                    Some(v) => v,
                    None => {
                        errors.push(format!("{}: line {}: {}: offset {:?}", src, n + 2, name, t));
                        continue;
                    }
                },
            };
            let values = match parse_values(&get(&f, col("values"))) {
                Ok(v) => v,
                Err(e) => {
                    errors.push(format!("{}: line {}: {}: {}", src, n + 2, name, e));
                    continue;
                }
            };
            if typ == Type::Enum && values.is_empty() {
                errors.push(format!("{}: line {}: {}: enum with no values", src, n + 2, name));
                continue;
            }
            let note = get(&f, col("note"));
            let sig = Signal {
                name: name.clone(),
                role,
                pipe: pipe as u8,
                id: id as u8,
                kind,
                join_ctl: num(&get(&f, col("join_ctl"))).map(|v| v as u16),
                join_fb: num(&get(&f, col("join_fb"))).map(|v| v as u16),
                ctl_mode: get(&f, col("ctl_mode")),
                typ,
                unit: get(&f, col("unit")),
                factor,
                offset,
                values,
                min,
                max: num(&get(&f, col("max"))),
                confidence: get(&f, col("confidence")),
                note: if note.is_empty() { scale } else { note },
                aliases: get(&f, col("alias")).split(',').map(str::trim).filter(|a| !a.is_empty()).map(String::from).collect(),
            };
            m.insert(sig);
        }
    }

    fn insert(&mut self, sig: Signal) {
        let fb = |s: &Signal| s.join_fb.map(|j| (s.role, s.pipe, s.id, kind_key(&s.kind), j));
        let ctl = |s: &Signal| {
            let mut joins: Vec<u16> = s.join_ctl.into_iter().collect();
            if let Some(pair) = s.ctl_mode.strip_prefix("pair:") {
                joins.extend(pair.split('/').filter_map(|x| x.trim().parse::<u16>().ok()));
            }
            joins.into_iter().map(|j| (s.role, s.pipe, s.id, kind_key(&s.kind), j)).collect::<Vec<_>>()
        };
        let i = match self.by_name.get(&sig.name) {
            Some(&i) => {
                if let Some(k) = fb(&self.signals[i]) {
                    if self.by_fb.get(&k) == Some(&i) {
                        self.by_fb.remove(&k);
                    }
                }
                for k in ctl(&self.signals[i]) {
                    if self.by_ctl.get(&k) == Some(&i) {
                        self.by_ctl.remove(&k);
                    }
                }
                self.signals[i] = sig;
                i
            }
            None => {
                self.signals.push(sig);
                self.by_name.insert(self.signals[self.signals.len() - 1].name.clone(), self.signals.len() - 1);
                self.signals.len() - 1
            }
        };
        if let Some(k) = fb(&self.signals[i]) {
            self.by_fb.insert(k, i);
        }
        for k in ctl(&self.signals[i]) {
            self.by_ctl.insert(k, i);
        }
        // An old name finds the signal, unless it is the name of another
        // signal (the lint refuses that in the tables of this repository).
        for a in self.signals[i].aliases.clone() {
            match self.by_name.get(&a) {
                Some(&j) if self.signals[j].name == a => {}
                _ => {
                    self.by_name.insert(a, i);
                }
            }
        }
    }


    pub fn get(&self, name: &str) -> Option<&Signal> {
        self.by_name.get(name).map(|&i| &self.signals[i])
    }

    /// The knob signal of a packet source, if the table has one.
    pub fn knob(&self, role: Role, pipe: u8, id: u8) -> Option<&Signal> {
        self.signals.iter().find(|s| s.kind == Kind::Knob && s.role == role && s.pipe == pipe && s.id == id)
    }

    /// The signal whose control is this join (or one join of its pair).
    pub fn by_control(&self, role: Role, pipe: u8, id: u8, kind: &Kind, join: u16) -> Option<&Signal> {
        self.by_ctl.get(&(role, pipe, id, kind_key(kind), join)).map(|&i| &self.signals[i])
    }

    /// The signal whose feedback is this join.
    pub fn by_feedback(&self, role: Role, pipe: u8, id: u8, kind: &Kind, join: u16) -> Option<&Signal> {
        self.by_fb.get(&(role, pipe, id, kind_key(kind), join)).map(|&i| &self.signals[i])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\n";

    #[test]
    fn layer_order() {
        let p = vec!["dmps3-4k-150-c".to_string(), "dmps3-4k-100-c".to_string(), "dmps3".to_string()];
        assert_eq!(
            layer_paths("/s", "/e", &p),
            vec![
                "/s/joinmap.tsv",
                "/s/joinmap-dmps3.tsv",
                "/e/joinmap-dmps3.tsv",
                "/s/joinmap-dmps3-4k-100-c.tsv",
                "/e/joinmap-dmps3-4k-100-c.tsv",
                "/s/joinmap-dmps3-4k-150-c.tsv",
                "/e/joinmap-dmps3-4k-150-c.tsv",
                "/e/joinmap.tsv",
            ]
        );
    }

    #[test]
    fn model_layer_adds_and_replaces() {
        let mut m = JoinMap::default();
        let mut e = Vec::new();
        m.add(&format!("{}a\tin\t1\t240\tdigital\t5\t5\nb\tout\t1\t240\tanalog\t7\t7\n", HEAD), "base", &mut e);
        m.add(&format!("{}b\tout\t1\t240\tanalog\t8\t9\nc\tin\t2\t3\tserial\t\t4\n", HEAD), "model", &mut e);
        assert!(e.is_empty(), "{:?}", e);
        assert_eq!(m.signals.len(), 3);
        assert_eq!(m.get("a").unwrap().join_fb, Some(5));
        assert_eq!(m.get("b").unwrap().join_ctl, Some(8));
        assert!(m.by_feedback(Role::Out, 1, 240, &Kind::Analog, 7).is_none());
        assert_eq!(m.by_feedback(Role::Out, 1, 240, &Kind::Analog, 9).unwrap().name, "b");
        assert_eq!(m.by_feedback(Role::In, 2, 3, &Kind::Serial, 4).unwrap().name, "c");
        // Control joins: b moved from 7 to 8.
        assert!(m.by_control(Role::Out, 1, 240, &Kind::Analog, 7).is_none());
        assert_eq!(m.by_control(Role::Out, 1, 240, &Kind::Analog, 8).unwrap().name, "b");
        let mut p = JoinMap::default();
        p.add(&format!("{}mute\tin\t1\t13\tdigital\t\t300\tpair:300/301\n", "name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\tctl_mode\n"), "p", &mut e);
        assert_eq!(p.by_control(Role::In, 1, 13, &Kind::Digital, 301).unwrap().name, "mute");
        assert_eq!(p.by_control(Role::In, 1, 13, &Kind::Digital, 300).unwrap().name, "mute");
    }

    const V2: &str = "name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\tctl_mode\ttype\tunit\tfactor\tvalues\tmin\tmax\n";

    fn v2(rows: &str) -> JoinMap {
        let mut m = JoinMap::default();
        let mut e = Vec::new();
        m.add(&format!("{}{}", V2, rows), "t", &mut e);
        assert!(e.is_empty(), "{:?}", e);
        m
    }

    #[test]
    fn types_and_conversion() {
        let m = v2("vol\tin\t1\t13\tanalog\t319\t319\tvalue\tint\tdB\t0.1\t\t-800\t100\n\
                    src\tin\t1\t0\tanalog\t2\t42\tvalue\tenum\t\t\t0=none,1=vga_1,5=hdmi_1\t0\t8\n\
                    vid\tin\t1\t1\tdigital\t\t402\t\tbool_inv\n\
                    hz\tin\t1\t1\tanalog\t\t403\t\tuint\tHz\n\
                    knob\tout\t2\t20\tknob\t\t\t\tclicks\t\t0.25\n");
        let vol = m.get("vol").unwrap();
        assert_eq!(vol.natural(&json!(65336)), json!(-20.0));
        assert_eq!(vol.natural(&json!(100)), json!(10.0));
        assert_eq!(vol.wire_analog(&json!(-20.0)).unwrap(), -200);
        assert_eq!(vol.wire_analog(&json!(-20.04)).unwrap(), -200);
        assert!(vol.wire_analog(&json!(-90)).is_err());
        assert!(vol.wire_analog(&json!("loud")).is_err());
        assert_eq!(vol.meta()["min"], json!(-80.0));
        assert_eq!(vol.meta()["unit"], json!("dB"));
        let src = m.get("src").unwrap();
        assert_eq!(src.natural(&json!(5)), json!("hdmi_1"));
        assert_eq!(src.natural(&json!(7)), json!(7));
        assert_eq!(src.wire_analog(&json!("vga_1")).unwrap(), 1);
        assert_eq!(src.wire_analog(&json!(5)).unwrap(), 5);
        assert!(src.wire_analog(&json!("vga_9")).is_err());
        assert_eq!(src.meta()["values"], json!(["none", "vga_1", "hdmi_1"]));
        assert_eq!(m.get("vid").unwrap().natural(&json!(true)), json!(false));
        assert!(m.get("vid").unwrap().inverted());
        assert_eq!(m.get("hz").unwrap().natural(&json!(60)), json!(60));
        let k = m.knob(Role::Out, 2, 20).unwrap();
        assert_eq!(k.steps_per_click(), 4);
        assert_eq!(k.meta()["readable"], json!(true));
    }

    #[test]
    fn offset() {
        let m = v2_with("name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\tctl_mode\ttype\tunit\tfactor\toffset\tmin\tmax\n",
                        "lvl\tin\t1\t13\tanalog\t320\t320\tvalue\tint\tdB\t0.1\t100\t-800\t100\n");
        let lvl = m.get("lvl").unwrap();
        assert_eq!(lvl.natural(&json!(100)), json!(0.0));
        assert_eq!(lvl.natural(&json!(0)), json!(-10.0));
        assert_eq!(lvl.wire_analog(&json!(0.0)).unwrap(), 100);
        assert_eq!(lvl.wire_analog(&json!(-6.5)).unwrap(), 35);
        assert!(lvl.wire_analog(&json!(1.0)).is_err());
        assert_eq!(lvl.meta()["min"], json!(-90.0));
        assert_eq!(lvl.meta()["max"], json!(0.0));
        let mut e = Vec::new();
        JoinMap::default().add("name\tmcu\tpipe\tid\tkind\toffset\nx\tin\t1\t1\tanalog\tten\n", "t", &mut e);
        assert_eq!(e.len(), 1, "{:?}", e);
    }

    fn v2_with(head: &str, rows: &str) -> JoinMap {
        let mut m = JoinMap::default();
        let mut e = Vec::new();
        m.add(&format!("{}{}", head, rows), "t", &mut e);
        assert!(e.is_empty(), "{:?}", e);
        m
    }

    #[test]
    fn aliases() {
        let mut m = JoinMap::default();
        let mut e = Vec::new();
        m.add("name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\ttype\talias\n\
               out.analog.volume\tin\t1\t13\tanalog\t319\t319\tint\tout.analog.master_volume, vol\n\
               b\tin\t1\t13\tanalog\t320\t320\tint\tb_old\n", "t", &mut e);
        assert!(e.is_empty(), "{:?}", e);
        assert_eq!(m.get("out.analog.master_volume").unwrap().name, "out.analog.volume");
        assert_eq!(m.get("vol").unwrap().name, "out.analog.volume");
        assert_eq!(m.get("b_old").unwrap().name, "b");
        assert_eq!(m.signals.len(), 2);
        assert_eq!(m.get("out.analog.volume").unwrap().meta()["alias"], json!(["out.analog.master_volume", "vol"]));
        // An alias never hides a real name.
        m.add("name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\ttype\talias\nc\tin\t1\t13\tanalog\t321\t321\tint\tb\n", "t2", &mut e);
        assert_eq!(m.get("b").unwrap().name, "b");
    }

    #[test]
    fn bad_rows_and_v1() {
        let mut m = JoinMap::default();
        let mut e = Vec::new();
        m.add(&format!("{}a\tin\t1\t1\tanalog\t1\t1\t\tfloat\nb\tin\t1\t1\tanalog\t1\t2\t\tenum\n\
                        c\tin\t1\t1\tanalog\t1\t3\t\tenum\t\t\t0=1\n", V2), "t", &mut e);
        assert_eq!(e.len(), 3, "{:?}", e);
        // A table v1 row: the type comes from the scale.
        let mut m = JoinMap::default();
        m.add("name\tmcu\tpipe\tid\tkind\tjoin_ctl\tjoin_fb\tctl_mode\tscale\tmin\tmax\n\
               v\tin\t1\t13\tanalog\t319\t319\tvalue\t0.1 dB\t-800\t100\n\
               i\tin\t1\t1\tdigital\t\t402\t\tinvert (wire 1 = no video)\n", "v1", &mut e);
        assert_eq!(m.get("v").unwrap().typ, Type::Int);
        assert_eq!(m.get("v").unwrap().natural(&json!(65336)), json!(-200));
        assert_eq!(m.get("i").unwrap().typ, Type::BoolInv);
    }
}
