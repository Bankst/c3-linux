// SPDX-License-Identifier: GPL-2.0-or-later
//! c3hwd: the hardware daemon of a Crestron 3-Series unit that runs Linux.
//! On a DMPS3 it owns the USB link to the IN and OUT MCUs ("IO Processor",
//! Cresnet packets on vendor bulk pipes) and serves a JSON-lines API on a
//! Unix socket.
//!
//!   c3hwd serve [SOCKET] [GROUP]   run the daemon (default /run/c3hwd.sock)
//!   c3hwd probe                    list the MCUs
//!   c3hwd usb                      list the USB devices and who uses them
//!                                  ("new": a device to look at, usb.rs)
//!   c3hwd watch [FILTER]           live log of the events, with the signal
//!                                  names (tools.rs)
//!   c3hwd joins [FILTER] [--tsv]   every join that the MCUs report, named
//!                                  or not (tools.rs)
//!   c3hwd signals [PATTERN]        the named signals: type, values, access, value
//!   c3hwd trace [on|off]           the packet trace in the c3hwd log
//!   c3hwd console <mcu> LINE       a console line through the daemon
//!   c3hwd rcon <in|out> "CMD"      remote console of an MCU (needs no daemon.
//!                                  Stop the daemon first, it owns the MCUs)
//!
//! API, one JSON object per line (requests and replies):
//!   {"cmd":"state"}                         the links and every reported join
//!   {"cmd":"subscribe"}                     then one event per line:
//!       {"ev":"digital"|"analog"|"serial"|"packet"|"link", "mcu", "pipe", "id", ...}
//!   {"cmd":"digital","mcu":"in","pipe":1,"id":240,"join":5,"value":true}
//!   {"cmd":"analog","mcu":"in","pipe":1,"id":240,"join":1,"value":3}
//!   {"cmd":"raw","mcu":"out","pipe":2,"id":240,"type":21,"data":"0119"}
//!   {"cmd":"update","mcu":"in"}             ask the MCU for its full state
//!   {"cmd":"rcon","mcu":"in","line":"VER"}  console line, reply {"text":...}
//!   The front panel has no logic in c3hwd: the buttons are digital joins
//!   and the knob gives "knob" events (raw steps). By name: panel.button.*
//!   (true while pressed), panel.led.* (off, amber, green_blink, green) and
//!   panel.knob ("click" events, whole clicks). A flow sets the button LEDs.
//!   {"cmd":"analog",...,"values":[[join,value],...]}   up to 16 joins in one packet.
//!     Analog values wait in a list per MCU (link.rs): a newer value of a join
//!     replaces one that still waits, so a fast client builds no queue.
//!   {"cmd":"fan"}                           temperatures, fan speed, fault (read only:
//!                                           c3hwd controls the fan, fan.rs)
//!   {"cmd":"msg","on":bool}                 a user message on the MSG LED
//!   {"cmd":"trace","on":bool}               packet and request log with times (trace.rs)
//!   {"cmd":"inject","mcu":"in","pipe":2,"hex":"1403000300"}   test: a packet as if from the MCU
//! Every event carries "ts": the monotonic clock in microseconds at publish.
//!   {"cmd":"names"[,"all":true]}           every named signal: name, kind, type, unit,
//!     values (enum), min, max (in the unit), settable, readable, confidence,
//!     note, value. "all" adds the signals with the confidence "guess".
//!   {"cmd":"usb"}                           every USB device and who uses it (usb.rs)
//!   {"cmd":"joins"[,"update":true]}         every join that the MCUs reported
//!     ("dir": "rx") and that c3hwd sent ("dir": "tx", the last value):
//!     [{dir, mcu, pipe, id, kind, join, value[, name, nvalue]}]. "update" first
//!     asks the IN and OUT MCUs for their full state (2 s).
//!   Each join that c3hwd sends gives an event {"ev":"sent","kind","mcu","pipe",
//!     "id","join","value"[,"signal","nvalue"]}: the name is in "signal", so a
//!     client that follows a named signal does not take it for feedback.
//!   {"cmd":"get","name":"input.5.sync_detected"}   an old name (alias) works too: the
//!     reply gives the current name in "name"
//!   {"cmd":"set","name":"out.analog.master_volume","value":-20.0}
//!   {"cmd":"set","values":{"switch.video_source":"hdmi_1","switch.audio_source":"hdmi_1"}}
//!   Values are in the units of the signal table (dB, Hz), enums by name,
//!   bool_inv already inverted. Events of a named join carry "name" and
//!   "nvalue" in the same form. The knob signal (panel.knob) gives events
//!   {"ev":"click","name","value":clicks}.
//!   {"cmd":"com_config","baud":9600,"parity":"none","data_bits":8,"stop_bits":1,
//!    "handshake":"none|rtscts|cts|rts|xonxoff","report_cts":false,"pace":0}
//!   {"cmd":"com_send","text":"hello\r"} or {"cmd":"com_send","hex":"68690d"}
//!   {"cmd":"com_rts","on":true}
//!   COM requests take "port": 1-3 (default 1). DMPS3: COM 1 = the OUT MCU port.
//!   CP3N: COM 1-3 = the Exar USB UARTs. {"cmd":"com_ports"} lists them.
//!   Events: {"ev":"com_rx","port","text","hex"}, {"ev":"com_error","port","error"}.
//! CP3 family I/O processor (USB 14be:0019, link "iop"):
//!   {"cmd":"relay","n":1-8,"on":bool}   {"cmd":"relays"}
//!   {"cmd":"versiport_mode","n":1-8,"mode":"din"|"dout"|"ain"}
//!   {"cmd":"versiport_set","n","on"}  {"cmd":"versiport_pullup","n","on"}  {"cmd":"versiports"}
//!   IR requests take "port": 1-8, cnet_cmd/cnet_send go to the IOP, rcon "mcu":"iop".
//!   Events: {"ev":"relay","n","on"}, {"ev":"versiport","n","kind","value"},
//!   {"ev":"iop","state":"ready"}, {"ev":"iop_log","level","text"}.
//!   {"cmd":"ir_send","pronto":"0000 006D ..."} or
//!   {"cmd":"ir_send","freq":38000,"header_us":[9000,4500,...],"repeat_us":[...],"min_repeat":1}
//!   {"cmd":"ir_send","code":"nec:11EE18E7"} (short forms nec, rc5, sony, samsung: irproto.rs)
//!   A short press (the header and min_repeat repeats). With "hold":true the code
//!   repeats until ir_stop or the next code. The codes of a port play in order (irq.rs).
//!   {"cmd":"ir_stop"}   {"cmd":"ir_serial","baud":9600,"text":"..."}
//!   {"cmd":"irc","op":"info"|"mark_low"|"raw"|"reports","value":bool}: commands to the
//!   c3-linux IR controller firmware (DMPS3). Events {"ev":"irc"}, and in raw mode
//!   {"ev":"ir_learn","times_us":[...],"pronto":"..."} for each received frame.
//!   op "status" (event with "status": running slot, state of slot a and b), "reset",
//!   "rollback" (back to the other slot), "update" (optional "dir" with irc-a.bin and
//!   irc-b.bin, default /usr/local/share/c3hwd/irc-fw, "chunk" bytes per part): writes the
//!   slot that does not run, restarts the IR controller in it and replies when the new
//!   image answers (ircfw.rs). Send no IR codes during an update.
//! Port events: {"ev":"com_rx","text","hex"}, {"ev":"com_cts","on"},
//! {"ev":"ir_in","press":true,"address","command","code"} / {"ev":"ir_in","press":false}.
//! Named signals come from the tables in /usr/local/share/c3hwd (joinmap.rs). Events of a
//! named feedback join carry "name" and "nvalue" (the value in the units of the table).
//! "id" defaults to 0xF0 (the host). Replies: {"ok":true,...} or {"ok":false,"error":...}.
//! More events: {"ev":"fan",...}, {"ev":"knob","steps":N}, {"ev":"msg","on":bool,"faults":[...]},
//! {"ev":"button","name":"sw-reset"} (SW-R: c3hwd restarts Node-RED, the start LED blinks until it answers).
//! USB HID (rear USB ports): {"ev":"hid","device","port","state":"attached"|"detached"},
//! {"ev":"hid","device","port","code","value":0|1|2} (Linux key code, value release, press,
//! repeat), {"ev":"hid","device","port","line"} (keyboard text up to Enter, US layout).
//! Serial signals: {"cmd":"set","name":"out.hdmi.cec_tx","value":"4004"} (binary
//! signals take hex, text signals take a string, or {"hex"} / {"text"}).
//! The IN MCU starts with silent outputs. c3hwd then writes their volumes,
//! program levels and mutes: the last values, or the start-up volume (audio.rs).
//! Audio presets and start-up volume (output "analog" = AUDIO OUT, "digital" = HDMI/DM):
//!   {"cmd":"preset_save"|"preset_recall"|"preset_clear","output":"analog","preset":1..5}
//!   {"cmd":"presets"}   {"cmd":"startup_volume","output":"analog","value":-20.0|null} (dB)
//! Input EDIDs (input 1-8 = VGA 1-4, HDMI 1-4):
//!   {"cmd":"edid_get","input":5}  -> {edid, version, error_flags, errors, edid_name}
//!   {"cmd":"edid_set","input":5,"from":"hdmi-out"|"dm-out"} or {...,"hex":"00ff..."}
//!     [,"edid_name":"LG"][,"mismatch":0|1|2]; the MCU answers with the block on join 206.

mod audio;
mod board;
mod buttons;
mod cresnet;
mod edid;
mod fan;
mod hid;
mod iop;
mod ircfw;
mod irproto;
mod irq;
mod joinmap;
mod leds;
mod link;
mod ports;
mod settings;
mod state;
mod trace;
mod tty;
mod tools;
mod usb;

use cresnet::Packet;
use link::{Event, Link, Role};
use serde_json::{json, Value};
use settings::Settings;
use state::State;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

struct Daemon {
    links: Vec<Arc<Link>>,
    state: Mutex<State>,
    subscribers: Mutex<Vec<Sender<String>>>,
    rcon: Mutex<Vec<(Role, Sender<String>)>>,
    settings: Mutex<Settings>,
    /// The restore of the saved auto mode and audio state after the IN MCU
    /// came up. From then on their changes are saved.
    in_restore: Mutex<audio::Restore>,
    /// A save of the audio state waits (save_soon).
    save_waits: std::sync::atomic::AtomicBool,
    /// The knob steps that are not a whole click yet, and the time of the
    /// last step.
    knob_acc: Mutex<(i32, Instant)>,
    /// The last value set of each signal with no feedback join (the DMPS3
    /// LEDs, the CP3 relays and versiport setup): get and names give it.
    commanded: Mutex<HashMap<String, Value>>,
    /// The joins that c3hwd sent to the MCUs, with the last value.
    sent: Mutex<State>,
    fan: Mutex<Option<fan::FanStatus>>,
    /// Active faults and messages. The MSG LED blinks while any is active.
    faults: Mutex<BTreeSet<String>>,
    msg_on: Mutex<Option<bool>>,
    started: Instant,
    joins: joinmap::JoinMap,
    cnet_tx: std::sync::atomic::AtomicU16,
    /// The board has the IN and OUT MCUs (a DMPS3): a missing link is a fault.
    mcus_expected: bool,
    /// COM ports on Linux serial devices (CP3N Exar USB UARTs).
    tty: tty::Ports,
    /// The board has the s3-cp3 I/O processor (CP3 family).
    iop_expected: bool,
    /// The IOP has its slot map: peripheral commands may go to it.
    iop_ready: std::sync::atomic::AtomicBool,
    /// Heartbeats without an ack in a row.
    iop_missed: std::sync::atomic::AtomicU32,
    /// The last commanded relay states (the IOP gives no relay feedback).
    relays: Mutex<[bool; iop::RELAYS as usize]>,
    /// The queue of each IR output port, by Cresnet ID and port.
    ir_queues: Mutex<HashMap<(u8, u8), Sender<irq::Job>>>,
    /// The raw frame of the IR controller firmware that is being put
    /// together (frame number, times in us).
    ir_raw: Mutex<(u8, Vec<u16>)>,
    /// During an IR controller update: the replies of the firmware go here.
    irc_wait: Mutex<Option<Sender<(u8, Vec<u8>)>>>,
    /// The RC5 toggle bit: it changes with each new press.
    rc5_toggle: std::sync::atomic::AtomicBool,
}

/// The text of a serial join from its stored hex data: the first byte is a
/// chunk flag (3 = whole string), the rest is text. NULs are dropped.
fn serial_text(hex: &str) -> Value {
    let b: Vec<u8> = (0..hex.len() / 2).filter_map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()).collect();
    let t: String = b.iter().skip(1).filter(|&&c| c != 0).map(|&c| c as char).collect();
    json!(t.trim_end())
}

/// The value of a named serial join: hex for binary signals, else text.
fn serial_value(sig: &joinmap::Signal, hex: &str) -> Value {
    if sig.raw() {
        json!(hex.get(2..).unwrap_or(""))
    } else {
        serial_text(hex)
    }
}

/// Longest serial value in one packet (LEN covers the type, the join, the flag).
const SERIAL_CHUNK: usize = 128;
/// Longest serial value that c3hwd sends (an EDID with extension blocks fits).
const SERIAL_LIMIT: usize = 4096;

/// A serial value as type 0x15 packets: [join BE][flag][chunk], flag 1 =
/// first, 0 = middle, 2 = last, 3 = whole (the MCUs send EDIDs this way).
fn serial_packets(id: u8, join: u16, data: &[u8]) -> Vec<Packet> {
    let chunks: Vec<&[u8]> = if data.is_empty() { vec![&[]] } else { data.chunks(SERIAL_CHUNK).collect() };
    let n = chunks.len();
    chunks
        .into_iter()
        .enumerate()
        .map(|(i, c)| {
            let flag = u8::from(i == 0) | if i + 1 == n { 2 } else { 0 };
            let mut d = join.to_be_bytes().to_vec();
            d.push(flag);
            d.extend_from_slice(c);
            Packet::new(id, cresnet::T_SERIAL, &d)
        })
        .collect()
}

/// "port": the COM port number, 1 when it is not given.
fn com_port(req: &Value) -> usize {
    req["port"].as_u64().unwrap_or(1) as usize
}

/// "output": "analog" (AUDIO OUT) or "digital" (HDMI and DM OUT).
fn output(req: &Value) -> Result<&str, String> {
    match req["output"].as_str() {
        Some(o @ ("analog" | "digital")) => Ok(o),
        _ => Err("output must be \"analog\" or \"digital\"".into()),
    }
}

/// The settings key of a preset: "<output>.<1-5>".
fn preset_key(req: &Value) -> Result<String, String> {
    let n = req["preset"].as_u64().filter(|n| (1..=5).contains(n)).ok_or("preset must be 1..5")?;
    Ok(format!("{}.{}", output(req)?, n))
}


impl Daemon {
    /// The present value of a named signal (feedback join), or null.
    fn named_value(&self, sig: &joinmap::Signal) -> Value {
        let Some(j) = sig.join_fb else {
            return self.commanded.lock().unwrap().get(&sig.name).cloned().unwrap_or(Value::Null);
        };
        let key = format!("{}/{}/{:02x}", sig.role.name(), sig.pipe, sig.id);
        let st = self.state.lock().unwrap();
        let Some(ids) = st.ids.get(&key) else { return Value::Null };
        match sig.kind {
            joinmap::Kind::Digital => ids.digital.get(&j).map(|v| sig.natural(&json!(v))).unwrap_or(Value::Null),
            joinmap::Kind::Analog => ids.analog.get(&j).map(|&v| sig.natural(&json!(v))).unwrap_or(Value::Null),
            joinmap::Kind::Serial => ids.serial.get(&format!("{:04x}", j)).map(|d| serial_value(sig, d)).unwrap_or(Value::Null),
            // The knob has no state, only click events.
            joinmap::Kind::Knob => Value::Null,
        }
    }

    /// Every join in the state, with the signal name where the table has
    /// one for its feedback.
    fn join_list(&self) -> Vec<Value> {
        let mut out = self.joins_of(&self.state.lock().unwrap(), true);
        out.extend(self.joins_of(&self.sent.lock().unwrap(), false));
        out
    }

    /// The joins of a state with "dir": "rx" (reported by the MCUs, named
    /// by the feedback join) or "tx" (sent by c3hwd, named by the control
    /// join, the last value sent).
    fn joins_of(&self, st: &State, received: bool) -> Vec<Value> {
        let mut out = Vec::new();
        for (key, s) in &st.ids {
            let mut it = key.split('/');
            let (Some(mcu), Some(pipe), Some(id)) = (it.next(), it.next(), it.next()) else { continue };
            let (Some(role), Ok(pipe), Ok(id)) = (Role::from_name(mcu), pipe.parse::<u8>(), u8::from_str_radix(id, 16)) else { continue };
            let mut add = |kind: joinmap::Kind, join: u16, value: Value| {
                let kname = format!("{:?}", kind).to_lowercase();
                let dir = if received { "rx" } else { "tx" };
                let mut e = json!({"dir": dir, "mcu": mcu, "pipe": pipe, "id": id, "kind": kname, "join": join, "value": value});
                let sig = if received {
                    self.joins.by_feedback(role, pipe, id, &kind, join)
                } else {
                    self.joins.by_control(role, pipe, id, &kind, join)
                };
                if let Some(sig) = sig {
                    e["name"] = json!(sig.name);
                    if received || !(sig.ctl_mode.starts_with("pair:") || sig.ctl_mode == "pulse") {
                        e["nvalue"] = match kind {
                            joinmap::Kind::Serial => serial_value(sig, value.as_str().unwrap_or("")),
                            _ => sig.natural(&value),
                        };
                    }
                }
                out.push(e);
            };
            for (&j, &v) in &s.digital {
                add(joinmap::Kind::Digital, j, json!(v));
            }
            for (&j, &v) in &s.analog {
                add(joinmap::Kind::Analog, j, json!(v));
            }
            for (k, d) in &s.serial {
                if let Ok(j) = u16::from_str_radix(k, 16) {
                    add(joinmap::Kind::Serial, j, json!(d));
                }
            }
        }
        out
    }

    /// A join packet went to an MCU: keep the values (the list of all
    /// joins) and send one "sent" event per join. The signal name is in
    /// "signal", not in "name": a client that follows a named signal must
    /// not take a send for its feedback.
    fn on_sent(self: &Arc<Self>, r: Role, pipe: u8, p: &Packet) {
        let _ = self.sent.lock().unwrap().apply(r, pipe, p);
        if r == Role::In && pipe == 1 && p.id == cresnet::ID_AUDIO {
            let again = self.in_restore.lock().unwrap().sent(p);
            if !again.is_empty() {
                let d = Arc::clone(self);
                thread::spawn(move || d.write_audio(&again));
            }
        }
        let mut evs = Vec::new();
        for (j, on) in p.digital_joins() {
            evs.push(self.sent_event(r, pipe, p.id, joinmap::Kind::Digital, j, json!(on)));
        }
        for (j, v) in p.analog_joins() {
            evs.push(self.sent_event(r, pipe, p.id, joinmap::Kind::Analog, j, json!(v)));
        }
        if p.ptype == cresnet::T_SERIAL && p.payload.len() >= 3 {
            let j = u16::from_be_bytes([p.payload[0], p.payload[1]]);
            let data = &p.payload[3..];
            let mut e = self.sent_event(r, pipe, p.id, joinmap::Kind::Serial, j, json!(state::hex(data)));
            e["text"] = json!(data.iter().map(|&c| if (0x20..0x7f).contains(&c) { c as char } else { '.' }).collect::<String>());
            evs.push(e);
        }
        for e in evs {
            self.publish(e);
        }
    }

    fn sent_event(&self, r: Role, pipe: u8, id: u8, kind: joinmap::Kind, join: u16, value: Value) -> Value {
        let kname = format!("{:?}", kind).to_lowercase();
        let mut e = json!({"ev": "sent", "kind": kname, "mcu": r.name(), "pipe": pipe, "id": id, "join": join, "value": value});
        if let Some(sig) = self.joins.by_control(r, pipe, id, &kind, join) {
            e["signal"] = json!(sig.name);
            let plain = !(sig.ctl_mode.starts_with("pair:") || sig.ctl_mode == "pulse");
            if plain && kind != joinmap::Kind::Serial {
                e["nvalue"] = sig.natural(&value);
            }
        }
        e
    }

    /// Writes several named signals. The analog values (control mode
    /// "value") of one MCU pipe and ID go in one packet (up to 16 joins),
    /// for example the video and the audio source of a route. The others
    /// go one by one, in the order of the request.
    fn set_many(&self, vals: &serde_json::Map<String, Value>) -> Result<Value, String> {
        let mut groups: Vec<((Role, u8, u8), Vec<(u16, i32)>)> = Vec::new();
        let mut errors = Vec::new();
        for (name, v) in vals {
            let Some(sig) = self.joins.get(name) else {
                errors.push(format!("unknown signal {:?}", name));
                continue;
            };
            if sig.role == Role::Iop {
                if let Err(e) = self.iop_check() {
                    errors.push(e);
                    continue;
                }
            }
            let grouped = sig.kind == joinmap::Kind::Analog && !sig.ctl_mode.starts_with("pair:") && sig.join_ctl.is_some();
            if grouped {
                match sig.wire_analog(v) {
                    Ok(w) => {
                        self.after_set(sig, v);
                        let key = (sig.role, sig.pipe, sig.id);
                        let j = sig.join_ctl.unwrap_or(0);
                        match groups.iter_mut().find(|(k, g)| *k == key && g.len() < 16) {
                            Some((_, g)) => g.push((j, w as i32)),
                            None => groups.push((key, vec![(j, w as i32)])),
                        }
                    }
                    Err(e) => errors.push(e),
                }
            } else if let Err(e) = self.set_named(name, v) {
                errors.push(e);
            }
        }
        for ((role, pipe, id), pairs) in groups {
            if let Err(e) = self.link(role.name()).and_then(|l| l.send_analog(pipe, id, &pairs)) {
                errors.push(e);
            }
        }
        if errors.is_empty() {
            Ok(json!({}))
        } else {
            Err(errors.join("; "))
        }
    }

    /// Whole knob clicks from knob steps. The steps add up. A part of a
    /// click with no further step for 1 s is dropped.
    fn knob_clicks(&self, steps: i32, per_click: i32) -> i32 {
        let mut k = self.knob_acc.lock().unwrap();
        if k.1.elapsed() > Duration::from_secs(1) {
            k.0 = 0;
        }
        k.0 += steps;
        k.1 = Instant::now();
        let clicks = k.0 / per_click;
        k.0 -= clicks * per_click;
        clicks
    }

    /// Writes a named signal according to its control mode.
    fn set_named(&self, name: &str, value: &Value) -> Result<Value, String> {
        let sig = self.joins.get(name).ok_or_else(|| format!("unknown signal {:?}", name))?;
        if sig.role == Role::Iop {
            self.iop_check()?;
        }
        let r = self.set_signal(sig, value)?;
        self.after_set(sig, value);
        Ok(r)
    }

    /// After a set: a signal with no feedback keeps the value (get, names,
    /// and an event for c3-signal). A relay also updates the relay state.
    fn after_set(&self, sig: &joinmap::Signal, value: &Value) {
        if sig.join_fb.is_some() || sig.ctl_mode == "pulse" || sig.ctl_mode.starts_with("pair:") {
            return;
        }
        let v = match sig.kind {
            joinmap::Kind::Digital => json!(value.as_bool().unwrap_or_else(|| value.as_i64().is_some_and(|n| n != 0))),
            joinmap::Kind::Analog => match sig.wire_analog(value) {
                Ok(w) => sig.natural(&json!(w as u16)),
                Err(_) => return,
            },
            _ => value.clone(),
        };
        if sig.role == Role::Iop && sig.id == iop::ID_RELAY && sig.kind == joinmap::Kind::Digital {
            if let Some(j) = sig.join_ctl.filter(|j| *j < iop::RELAYS as u16) {
                let on = v.as_bool().unwrap_or(false);
                self.relays.lock().unwrap()[j as usize] = on;
                self.publish(json!({"ev": "relay", "n": j + 1, "on": on}));
            }
        }
        self.commanded.lock().unwrap().insert(sig.name.clone(), v.clone());
        self.publish(json!({"ev": "set", "name": sig.name, "value": v, "nvalue": v}));
    }

    /// Writes a signal according to its control mode.
    fn set_signal(&self, sig: &joinmap::Signal, value: &Value) -> Result<Value, String> {
        let name = sig.name.as_str();
        let link = self.link(sig.role.name())?;
        let pulse = |j: u16| -> Result<(), String> {
            link.send(sig.pipe, &cresnet::digital(sig.id, j, true))?;
            link.send(sig.pipe, &cresnet::digital(sig.id, j, false))
        };
        let truthy = |v: &Value| v.as_bool().unwrap_or_else(|| v.as_i64().map(|n| n != 0).unwrap_or(false));
        let mode = sig.ctl_mode.as_str();
        if let Some(pair) = mode.strip_prefix("pair:") {
            let mut it = pair.split('/').map(|x| x.trim().parse::<u16>());
            let (Some(Ok(on)), Some(Ok(off))) = (it.next(), it.next()) else {
                return Err(format!("{}: bad pair {:?}", name, pair));
            };
            pulse(if truthy(value) { on } else { off })?;
            return Ok(json!({}));
        }
        let j = sig.join_ctl.ok_or_else(|| format!("{} has no control join", name))?;
        match (&sig.kind, mode) {
            (joinmap::Kind::Digital, "pulse") => pulse(j)?,
            (joinmap::Kind::Digital, _) => link.send(sig.pipe, &cresnet::digital(sig.id, j, truthy(value) != sig.inverted()))?,
            (joinmap::Kind::Analog, _) => {
                let v = sig.wire_analog(value)?;
                link.send_analog(sig.pipe, sig.id, &[(j, v as i32)])?;
            }
            (joinmap::Kind::Knob, _) => return Err(format!("{} cannot be set", name)),
            (joinmap::Kind::Serial, _) => {
                // A string, or {"hex"} / {"text"}. A string is hex for binary signals.
                let data = match value {
                    Value::String(t) if sig.raw() => ports::bytes(&json!({"hex": t}))?,
                    Value::String(t) => t.chars().map(|c| c as u32).map(|c| u8::try_from(c).map_err(|_| "text must be Latin-1".to_string())).collect::<Result<_, _>>()?,
                    v => ports::bytes(v)?,
                };
                if data.len() > SERIAL_LIMIT {
                    return Err(format!("{}: {} bytes, the limit is {}", name, data.len(), SERIAL_LIMIT));
                }
                for pk in serial_packets(sig.id, j, &data) {
                    link.send(sig.pipe, &pk)?;
                }
            }
        }
        Ok(json!({}))
    }

    /// The signals that an audio preset of one output keeps: the settable
    /// levels, mutes and tone controls of that output.
    /// The volume limits are not part of a preset.
    fn preset_signals(&self, output: &str) -> Vec<&joinmap::Signal> {
        let prefix = format!("out.{}.", output);
        self.joins
            .signals
            .iter()
            .filter(|s| s.name.starts_with(&prefix))
            .filter(|s| s.kind != joinmap::Kind::Serial && s.ctl_mode != "pulse")
            .filter(|s| s.join_ctl.is_some() || s.ctl_mode.starts_with("pair:"))
            .filter(|s| !s.name.ends_with("_volume") || s.name.ends_with(".master_volume"))
            .collect()
    }

    /// The EDID signal of "input": 1-8 (VGA 1-4, HDMI 1-4).
    fn edid_signal(&self, req: &Value) -> Result<&joinmap::Signal, String> {
        let n = req["input"].as_u64().filter(|n| (1..=8).contains(n)).ok_or("input must be 1..8")?;
        self.joins.get(&format!("input.{}.edid", n)).ok_or_else(|| format!("no signal input.{}.edid", n))
    }

    /// A missing link of this MCU is a fault on this board.
    fn link_expected(&self, r: Role) -> bool {
        match r {
            Role::Iop => self.iop_expected,
            _ => self.mcus_expected,
        }
    }

    /// The IOP start sequence: program status, the slot map (nothing may go
    /// to the IOP before it), the heartbeat timeout, then the version line.
    fn iop_start(self: &Arc<Self>) {
        self.iop_ready.store(false, std::sync::atomic::Ordering::SeqCst);
        let d = Arc::clone(self);
        thread::spawn(move || {
            let Ok(l) = d.link("iop").cloned() else { return };
            thread::sleep(Duration::from_millis(500));
            for pk in [iop::program_status(), iop::slot_map()] {
                if let Err(e) = l.send(2, &pk) {
                    eprintln!("c3hwd: iop start: {}", e);
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            for _ in 0..40 {
                if d.iop_ready.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
            if !d.iop_ready.load(std::sync::atomic::Ordering::SeqCst) {
                eprintln!("c3hwd: iop: no reply to the slot map");
                d.fault("IOP no slot map reply", true);
                return;
            }
            d.fault("IOP no slot map reply", false);
            let _ = l.send(2, &iop::heartbeat_config(iop::HEARTBEAT_TIMEOUT_S));
            thread::sleep(Duration::from_millis(50));
            let _ = l.send(2, &iop::heartbeat());
            // The relays open at the IOP start: the last state is "all open".
            *d.relays.lock().unwrap() = [false; iop::RELAYS as usize];
            // The IOP forgot the versiport setup: set it again. The relays
            // and the outputs stay open (the IOP opens them at its start).
            let setup: Vec<(String, Value)> = {
                let c = d.commanded.lock().unwrap();
                d.joins
                    .signals
                    .iter()
                    .filter(|s| s.role == Role::Iop)
                    .filter(|s| s.join_ctl.is_some_and(|j| iop::is_setup_join(s.id, s.kind == joinmap::Kind::Analog, j)))
                    .filter_map(|s| c.get(&s.name).map(|v| (s.name.clone(), v.clone())))
                    .collect()
            };
            for (name, v) in &setup {
                if let Err(e) = d.set_named(name, v) {
                    eprintln!("c3hwd: iop: setup {}: {}", name, e);
                }
            }
            if !setup.is_empty() {
                eprintln!("c3hwd: iop: versiport setup set again ({} values)", setup.len());
            }
            // The relays and outputs are open now: tell the clients.
            let opened: Vec<String> = {
                let mut c = d.commanded.lock().unwrap();
                let closed: Vec<String> = d
                    .joins
                    .signals
                    .iter()
                    .filter(|s| s.role == Role::Iop && s.join_fb.is_none() && s.kind == joinmap::Kind::Digital)
                    .filter(|s| !s.join_ctl.is_some_and(|j| iop::is_setup_join(s.id, false, j)))
                    .filter(|s| c.get(&s.name) == Some(&json!(true)))
                    .map(|s| s.name.clone())
                    .collect();
                for name in &closed {
                    c.insert(name.clone(), json!(false));
                }
                closed
            };
            for name in opened {
                d.publish(json!({"ev": "set", "name": name, "value": false, "nvalue": false}));
            }
        });
    }

    /// Peripheral commands go to the IOP only after its slot map.
    fn iop_check(&self) -> Result<(), String> {
        if self.iop_ready.load(std::sync::atomic::Ordering::SeqCst) {
            Ok(())
        } else {
            Err("the I/O processor is not ready (no slot map yet)".into())
        }
    }

    /// The IR output of a request: DMPS3 = the IR OUT port of the OUT MCU,
    /// CP3 family = IR OUT "port" 1-8 of the IOP.
    fn ir_target(&self, req: &Value) -> Result<(&Arc<Link>, ports::IrTarget), String> {
        if self.iop_expected {
            let n = req["port"].as_u64().unwrap_or(1);
            if !(1..=iop::IR_PORTS as u64).contains(&n) {
                return Err(format!("IR port {}: 1-{}", n, iop::IR_PORTS));
            }
            self.iop_check()?;
            Ok((self.link("iop")?, ports::IrTarget { id: iop::ID_IR, port: (n - 1) as u8 }))
        } else {
            Ok((self.link("out")?, ports::DMPS3_IR))
        }
    }

    /// Puts an IR job in the queue of its port, and starts the worker of
    /// the port at its first job.
    fn ir_queue(&self, link: &Arc<Link>, t: ports::IrTarget, job: irq::Job) -> Result<(), String> {
        let mut queues = self.ir_queues.lock().unwrap();
        let tx = queues.entry((t.id, t.port)).or_insert_with(|| irq::start(link.clone(), t));
        tx.send(job).map_err(|_| "the IR queue stopped".to_string())
    }

    /// Puts the raw parts of a learned frame together. The last part
    /// publishes {"ev":"ir_learn","times_us":[...],"pronto":"..."}.
    fn ir_raw_part(&self, ev: &Value) {
        let seq = ev["seq"].as_u64().unwrap_or(0) as u8;
        let part = ev["part"].as_u64().unwrap_or(0);
        let times: Vec<u16> = ev["times"].as_array().map(|a| a.iter().filter_map(|v| v.as_u64()).map(|v| v as u16).collect()).unwrap_or_default();
        let done = {
            let mut raw = self.ir_raw.lock().unwrap();
            if part == 0 || raw.0 != seq {
                *raw = (seq, Vec::new());
            }
            raw.1.extend(times);
            if ev["last"].as_bool() == Some(true) {
                Some(std::mem::take(&mut raw.1))
            } else {
                None
            }
        };
        if let Some(t) = done {
            self.publish(json!({"ev": "ir_learn", "times_us": t, "pronto": ports::pronto_from_times(&t)}));
        }
    }

    /// Updates the IR controller firmware (ircfw.rs): writes the image of
    /// the slot that does not run, part by part with a reply for each,
    /// then restarts the IR controller and waits for the new image.
    fn irc_update(&self, req: &Value) -> Result<Value, String> {
        let dir = req["dir"].as_str().unwrap_or(ircfw::DIR).to_string();
        let chunk = (req["chunk"].as_u64().unwrap_or(128).clamp(16, 250) & !1) as usize;
        let l = self.link("out")?;
        let (tx, rx) = mpsc::channel();
        {
            let mut w = self.irc_wait.lock().unwrap();
            if w.is_some() {
                return Err("irc update: an update runs".into());
            }
            *w = Some(tx);
        }
        let ask = |sub: u8, data: &[u8], wait: Duration| -> Result<Vec<u8>, String> {
            while rx.try_recv().is_ok() {}
            l.send(ports::PIPE, &ircfw::packet(sub, data))?;
            let end = Instant::now() + wait;
            while let Some(left) = end.checked_duration_since(Instant::now()) {
                match rx.recv_timeout(left) {
                    Ok((s, d)) if s == sub => return Ok(d),
                    Ok(_) => continue,
                    Err(_) => break,
                }
            }
            Err(format!("irc update: no reply to command {:02x}", sub))
        };
        let status = |r: &[u8], what: &str| -> Result<(), String> {
            match r.first() {
                Some(&ircfw::ST_OK) => Ok(()),
                Some(&st) => Err(format!("irc update: {}: {}", what, ircfw::status_name(st))),
                None => Err(format!("irc update: {}: empty reply", what)),
            }
        };
        let started = Instant::now();
        let result = (|| -> Result<Value, String> {
            let st = ask(ircfw::SUB_STATUS, &[], Duration::from_secs(2))
                .map_err(|_| "irc update: no reply: the stock IR controller firmware runs (load irc-fw by SWD first)".to_string())?;
            let run = ircfw::running(&st).ok_or("irc update: bad status reply")?;
            let target = 1 - run;
            let path = format!("{}/irc-{}.bin", dir, ircfw::slot_name(target));
            let b = std::fs::read(&path).map_err(|e| format!("irc update: {}: {}", path, e))?;
            let img = ircfw::image(&b).map_err(|e| format!("{}: {}", path, e))?;
            if img.base != ircfw::SLOTS[target] {
                return Err(format!("irc update: {} is not linked for slot {}", path, ircfw::slot_name(target)));
            }
            status(&ask(ircfw::SUB_BEGIN, &ircfw::begin(&img).payload[2..], Duration::from_secs(3))?, "begin")?;
            let mut off = 0;
            while off < img.len {
                let n = chunk.min(img.len - off);
                let part = ircfw::data(off, &b[off..off + n]);
                let mut done = false;
                for _ in 0..3 {
                    let Ok(r) = ask(ircfw::SUB_DATA, &part.payload[2..], Duration::from_secs(2)) else { continue };
                    let next = if r.len() >= 3 { u16::from_le_bytes([r[1], r[2]]) as usize } else { 0 };
                    match r.first() {
                        // A part sent again after a lost reply: the
                        // firmware has it already.
                        Some(&ircfw::ST_OK) | Some(&ircfw::ST_OFFSET) if next == off + n => {
                            done = true;
                            break;
                        }
                        Some(&ircfw::ST_OFFSET) if next == off => continue,
                        _ => status(&r, &format!("part at {}", off))?,
                    }
                }
                if !done {
                    return Err(format!("irc update: no good reply for the part at {}", off));
                }
                off += n;
            }
            status(&ask(ircfw::SUB_END, &[], Duration::from_secs(3))?, "check")?;
            let written_ms = started.elapsed().as_millis() as u64;
            ask(ircfw::SUB_RESET, &[], Duration::from_secs(2))?;
            // The stage checks the slots, the new image starts. Its first
            // packet (a status request) confirms it. Ask at once and often:
            // a new image with no packet in 1 s resets and uses a try.
            // After 3 tries the old image answers.
            thread::sleep(Duration::from_millis(50));
            let mut last = None;
            for _ in 0..40 {
                if let Ok(st) = ask(ircfw::SUB_STATUS, &[], Duration::from_millis(250)) {
                    last = Some(st);
                    break;
                }
            }
            let st = last.ok_or("irc update: no reply after the restart (the OUT may restore the stock firmware at its next start)")?;
            let now = ircfw::running(&st).ok_or("irc update: bad status reply")?;
            let js = ircfw::status(&st).unwrap_or(Value::Null);
            if now != target {
                return Err(format!("irc update: slot {} was written, but slot {} runs: {}", ircfw::slot_name(target), ircfw::slot_name(now), js));
            }
            Ok(json!({"slot": ircfw::slot_name(target), "version": img.version, "bytes": img.len, "write_ms": written_ms, "status": js}))
        })();
        *self.irc_wait.lock().unwrap() = None;
        result
    }

    /// The Cresnet master: DMPS3 = OUT MCU pipe 3, CP3 family = IOP pipe 1.
    fn cnet_link(&self) -> Result<(&Arc<Link>, u8), String> {
        if self.iop_expected {
            self.iop_check()?;
            Ok((self.link("iop")?, 1))
        } else {
            Ok((self.link("out")?, 3))
        }
    }

    /// COM requests go to a Linux serial device, except COM 1 of a DMPS3
    /// (the COM port of the OUT MCU).
    fn com_on_tty(&self, req: &Value) -> bool {
        !(self.mcus_expected && com_port(req) == 1)
    }

    fn link(&self, mcu: &str) -> Result<&Arc<Link>, String> {
        self.links
            .iter()
            .find(|l| l.role.name() == mcu)
            .ok_or_else(|| format!("unknown mcu {:?}", mcu))
    }

    fn publish(&self, mut ev: Value) {
        if ev.is_object() {
            ev["ts"] = json!(trace::now_us());
        }
        let line = ev.to_string();
        self.subscribers.lock().unwrap().retain(|s| s.send(line.clone()).is_ok());
    }

    /// Sets or clears one fault and updates the MSG LED.
    fn fault(&self, name: &str, active: bool) {
        let changed = {
            let mut f = self.faults.lock().unwrap();
            if active { f.insert(name.to_string()) } else { f.remove(name) }
        };
        let faults: Vec<String> = self.faults.lock().unwrap().iter().cloned().collect();
        let on = !faults.is_empty();
        let mut cur = self.msg_on.lock().unwrap();
        if *cur != Some(on) {
            if on { leds::blink("msg", 1000, 1000) } else { leds::off("msg") }
            *cur = Some(on);
        }
        drop(cur);
        if changed {
            self.publish(json!({"ev": "msg", "on": on, "faults": faults}));
        }
    }

    fn send_all(&self, out: Vec<(Role, u8, Packet)>) {
        for (role, pipe, pk) in out {
            if let Ok(l) = self.link(role.name()) {
                if let Err(e) = l.send(pipe, &pk) {
                    eprintln!("c3hwd: start state send: {}", e);
                }
            }
        }
    }

    fn handle_event(self: &Arc<Self>, e: Event) {
        match e {
            Event::Up(r, mode) => {
                self.state.lock().unwrap().links.insert(r.name().into(), format!("up {}", mode));
                self.publish(json!({"ev": "link", "mcu": r.name(), "state": "up", "mode": mode}));
                self.fault(&format!("{} MCU link down", r.name()), false);
                if r == Role::Iop {
                    self.iop_start();
                }
                if r == Role::In {
                    let link = self.in_restore.lock().unwrap().next_link();
                    // The state dump arrives within a second of the update
                    // request. Then restore the saved state.
                    let d = Arc::clone(self);
                    thread::spawn(move || {
                        thread::sleep(Duration::from_secs(3));
                        d.restore_in(link);
                    });
                }
            }
            Event::Sent(r, pipe, p) => self.on_sent(r, pipe, &p),
            Event::Down(r) => {
                self.state.lock().unwrap().links.insert(r.name().into(), "down".into());
                self.publish(json!({"ev": "link", "mcu": r.name(), "state": "down"}));
                if r == Role::Iop {
                    self.iop_ready.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                if r == Role::In {
                    self.in_restore.lock().unwrap().next_link();
                }
                if self.link_expected(r) {
                    self.fault(&format!("{} MCU link down", r.name()), true);
                }
            }
            Event::Packet(r, pipe, p) => {
                trace!("rx {}/{} {}", r.name(), pipe, state::hex(&p.encode()));
                if r == Role::Iop {
                    if let Some((level, text)) = iop::log_line(&p) {
                        eprintln!("c3hwd: iop log {}: {}", level, text);
                        self.publish(json!({"ev": "iop_log", "level": level, "text": text}));
                        return;
                    }
                    if iop::is_slot_map_reply(&p) {
                        eprintln!("c3hwd: iop slot map acknowledged");
                        self.iop_ready.store(true, std::sync::atomic::Ordering::SeqCst);
                        self.publish(json!({"ev": "iop", "state": "ready"}));
                        return;
                    }
                    if iop::is_heartbeat_ack(&p) {
                        self.iop_missed.store(0, std::sync::atomic::Ordering::SeqCst);
                        self.fault("IOP heartbeat", false);
                        return;
                    }
                    if pipe == 1 {
                        leds::shot("net"); // Cresnet traffic
                    }
                }
                if p.ptype == cresnet::T_RCON {
                    let text = String::from_utf8_lossy(p.payload.get(1..).unwrap_or(&[])).to_string();
                    self.rcon.lock().unwrap().retain(|(role, s)| *role != r || s.send(text.clone()).is_ok());
                    return;
                }
                if r == Role::Out && pipe == 3 {
                    leds::shot("net"); // Cresnet traffic
                }
                if r == Role::Out && pipe == ports::PIPE {
                    if let Some(rep) = ircfw::reply(&p) {
                        if let Some(tx) = self.irc_wait.lock().unwrap().as_ref() {
                            if tx.send(rep).is_ok() {
                                return;
                            }
                        }
                    }
                    if let Some(ev) = ports::event(&p) {
                        if ev["ev"] == "ir_raw" {
                            self.ir_raw_part(&ev);
                            return;
                        }
                        let port_data = ev["ev"] != "com_cts";
                        self.publish(ev);
                        if port_data {
                            return; // COM data and IR codes are not join state
                        }
                    }
                }
                let mut evs = self.state.lock().unwrap().apply(r, pipe, &p);
                for ev in evs.iter_mut() {
                    if ev["ev"] == "serial" {
                        let Some(j) = ev["key"].as_str().and_then(|k| u16::from_str_radix(k, 16).ok()) else { continue };
                        if let Some(sig) = self.joins.by_feedback(r, pipe, p.id, &joinmap::Kind::Serial, j) {
                            ev["name"] = json!(sig.name);
                            ev["nvalue"] = serial_value(sig, ev["data"].as_str().unwrap_or(""));
                        }
                        continue;
                    }
                    let kind = match ev["ev"].as_str() {
                        Some("digital") => joinmap::Kind::Digital,
                        Some("analog") => joinmap::Kind::Analog,
                        _ => continue,
                    };
                    let Some(j) = ev["join"].as_u64() else { continue };
                    if let Some(sig) = self.joins.by_feedback(r, pipe, p.id, &kind, j as u16) {
                        ev["name"] = json!(sig.name);
                        ev["nvalue"] = sig.natural(&ev["value"]);
                    }
                }
                if r == Role::Iop && p.id == iop::ID_VERSIPORT {
                    let extra: Vec<Value> = evs
                        .iter()
                        .filter_map(|ev| {
                            let n = iop::versiport_of_report(ev["join"].as_u64()? as u16)?;
                            Some(json!({"ev": "versiport", "n": n, "kind": ev["ev"], "value": ev["value"]}))
                        })
                        .collect();
                    evs.extend(extra);
                }
                if r == Role::Out && pipe == 2 && p.id == cresnet::ID_PANEL && p.ptype == cresnet::T_KNOB && p.payload.len() >= 6 {
                    let steps = i16::from_be_bytes([p.payload[4], p.payload[5]]);
                    evs.push(json!({"ev": "knob", "steps": steps}));
                    // The named signal of the knob gives whole clicks.
                    if let Some(sig) = self.joins.knob(r, pipe, p.id) {
                        let c = self.knob_clicks(steps as i32, sig.steps_per_click());
                        if c != 0 {
                            evs.push(json!({"ev": "click", "name": sig.name, "value": c, "nvalue": c}));
                        }
                    }
                }
                let mut save_auto = None;
                let mut audio = Vec::new();
                for ev in &evs {
                    if ev["mcu"] == "in" && ev["pipe"] == 1 && ev["id"] == 0 && ev["ev"] == "digital" && ev["join"] == cresnet::J_AUTO {
                        save_auto = ev["value"].as_bool();
                    }
                    audio.extend(audio::reported_event(ev));
                }
                for ev in evs {
                    self.publish(ev);
                }
                // Before the restore, the MCU reports its start values.
                if (save_auto.is_none() && audio.is_empty()) || !self.in_restore.lock().unwrap().done {
                    return;
                }
                let mut set = self.settings.lock().unwrap();
                if let Some(a) = save_auto.filter(|a| *a != set.auto_mode) {
                    set.auto_mode = a;
                    set.save();
                }
                let mut changed = false;
                for (name, v) in audio {
                    changed |= set.audio.insert(name.to_string(), v) != Some(v);
                }
                drop(set);
                if changed {
                    self.save_soon();
                }
            }
        }
    }

    /// Writes the saved auto mode and audio state to the IN MCU, for the
    /// link with this number (audio::Restore).
    fn restore_in(self: &Arc<Self>, link: u32) {
        let mut auto_mode = Vec::new();
        let packets;
        {
            let mut restore = self.in_restore.lock().unwrap();
            if restore.link != link {
                return; // the link went down: the next link-up has its own restore
            }
            let st = self.state.lock().unwrap();
            let mut set = self.settings.lock().unwrap();
            let auto = st.ids.get("in/1/00").and_then(|x| x.digital.get(&cresnet::J_AUTO)).copied().unwrap_or(false);
            if auto != set.auto_mode {
                auto_mode.push((Role::In, 1, cresnet::digital(cresnet::ID_SWITCH, cresnet::J_AUTO, set.auto_mode)));
            }
            // With no report from the MCU, the saved values and the defaults.
            let none = state::IdState::default();
            let reported = st.ids.get("in/1/0d").unwrap_or(&none);
            let values = audio::plan(reported, &set.audio, &set.startup_volume, &restore.written);
            packets = audio::packets(&values);
            if set.audio != values {
                set.audio = values;
                self.save_soon();
            }
            restore.start(&packets);
        }
        self.send_all(auto_mode);
        self.write_audio(&packets);
        eprintln!("c3hwd: IN MCU: auto mode and audio state written");
    }

    /// Sends packets of the restore (audio::Restore) to the IN MCU.
    fn write_audio(&self, packets: &[Packet]) {
        for p in packets {
            if let Err(e) = self.link(Role::In.name()).and_then(|l| l.send(1, p)) {
                eprintln!("c3hwd: start state send: {}", e);
                self.in_restore.lock().unwrap().not_sent(p);
            }
        }
    }

    /// Saves the settings after 1 s. Changes in that time are in the same
    /// save, so a volume ramp does not write the card for each step.
    fn save_soon(self: &Arc<Self>) {
        use std::sync::atomic::Ordering;
        if self.save_waits.swap(true, Ordering::SeqCst) {
            return;
        }
        let d = Arc::clone(self);
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            d.save_waits.store(false, Ordering::SeqCst);
            d.settings.lock().unwrap().save();
        });
    }

    fn request(&self, req: &Value) -> Result<Value, String> {
        let cmd = req["cmd"].as_str().ok_or("no cmd")?;
        let mcu = || req["mcu"].as_str().ok_or_else(|| "no mcu".to_string());
        let pipe = req["pipe"].as_u64().unwrap_or(1) as u8;
        let id = req["id"].as_u64().unwrap_or(cresnet::ID_HOST as u64) as u8;
        match cmd {
            "state" => Ok(json!({"state": self.state.lock().unwrap().to_json()})),
            "trace" => {
                if let Some(on) = req["on"].as_bool() {
                    trace::set(on);
                }
                Ok(json!({"trace": trace::on(), "now_us": trace::now_us()}))
            }
            "update" => {
                self.link(mcu()?)?.send(1, &Packet::update_request())?;
                Ok(json!({}))
            }
            "digital" => {
                let j = req["join"].as_u64().ok_or("no join")? as u16;
                let on = req["value"].as_bool().ok_or("no value")?;
                let hi = ((j >> 8) as u8 & 0x7f) | if on { 0 } else { 0x80 };
                let p = Packet::new(id, cresnet::T_DIGITAL, &[j as u8, hi]);
                self.link(mcu()?)?.send(pipe, &p)?;
                Ok(json!({"sent": state::hex(&p.encode())}))
            }
            "analog" => {
                // Signed levels (for example -200 = -20.0 dB) go out as two's complement.
                let val = |v: &Value| v.as_i64().filter(|v| (-32768..=65535).contains(v)).ok_or("value must be -32768..65535");
                // One join, or "values": [[join, value], ...] in one packet.
                let pairs: Vec<(u16, i32)> = match req["values"].as_array() {
                    Some(a) if !a.is_empty() && a.len() <= 16 => a
                        .iter()
                        .map(|x| Ok((x[0].as_u64().filter(|j| *j <= 0xffff).ok_or("values: [[join, value], ...]")? as u16, val(&x[1])? as i32)))
                        .collect::<Result<_, String>>()?,
                    Some(_) => return Err("values: 1-16 pairs [join, value]".into()),
                    None => vec![(req["join"].as_u64().ok_or("no join")? as u16, val(&req["value"])? as i32)],
                };
                // Through the waiting list of the link: a newer value of a
                // join replaces one that still waits.
                let p = cresnet::analog(id, &pairs);
                self.link(mcu()?)?.send_analog(pipe, id, &pairs)?;
                Ok(json!({"sent": state::hex(&p.encode())}))
            }
            "raw" => {
                let t = req["type"].as_u64().ok_or("no type")? as u8;
                let hex = req["data"].as_str().unwrap_or("");
                if hex.len() % 2 != 0 || !hex.is_ascii() {
                    return Err("data must be hex".into());
                }
                let data = (0..hex.len() / 2)
                    .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16))
                    .collect::<Result<Vec<u8>, _>>()
                    .map_err(|e| e.to_string())?;
                let p = Packet::new(id, t, &data);
                self.link(mcu()?)?.send(pipe, &p)?;
                Ok(json!({"sent": state::hex(&p.encode())}))
            }
            "rcon" => {
                let l = self.link(mcu()?)?;
                let line = req["line"].as_str().ok_or("no line")?;
                let (tx, rx) = mpsc::channel();
                self.rcon.lock().unwrap().push((l.role, tx));
                if l.role == Role::Iop {
                    self.iop_check()?;
                    l.send(2, &iop::console(line))?;
                } else {
                    l.send(1, &Packet::rcon(line))?;
                }
                let end = Instant::now() + Duration::from_secs(4);
                let mut text = String::new();
                while let Some(left) = end.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) {
                        Ok(t) => {
                            text.push_str(&t);
                            if text.trim_end().ends_with('>') {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
                Ok(json!({"text": console_lines(&text)}))
            }
            "fan" => Ok(json!({"fan": *self.fan.lock().unwrap()})),
            "usb" => Ok(json!({"usb": usb::scan().iter().map(usb::Dev::to_json).collect::<Vec<_>>()})),
            "joins" => {
                if req["update"].as_bool().unwrap_or(false) {
                    // Only the DMPS3 MCUs: the update request is not known
                    // to be safe on the CP3 I/O processor.
                    let up: Vec<String> = {
                        let st = self.state.lock().unwrap();
                        st.links.iter().filter(|(k, v)| (*k == "in" || *k == "out") && v.starts_with("up")).map(|(k, _)| k.clone()).collect()
                    };
                    for m in &up {
                        if let Ok(l) = self.link(m) {
                            let _ = l.send(1, &Packet::update_request());
                        }
                    }
                    if !up.is_empty() {
                        thread::sleep(Duration::from_secs(2));
                    }
                }
                Ok(json!({"joins": self.join_list()}))
            }
            "names" => {
                // Signals with the confidence "guess" only with "all": true.
                let all = req["all"].as_bool().unwrap_or(false);
                let list: Vec<Value> = self
                    .joins
                    .signals
                    .iter()
                    .filter(|sig| all || sig.confidence != "guess")
                    .map(|sig| {
                        let mut m = sig.meta();
                        m["value"] = self.named_value(sig);
                        m
                    })
                    .collect();
                Ok(json!({"names": list}))
            }
            "get" => {
                let name = req["name"].as_str().ok_or("no name")?;
                let sig = self.joins.get(name).ok_or_else(|| format!("unknown signal {:?}", name))?;
                // The current name: the request can use an old name (alias).
                Ok(json!({"name": sig.name, "value": self.named_value(sig)}))
            }
            "set" => {
                if let Some(vals) = req["values"].as_object() {
                    return self.set_many(vals);
                }
                let name = req["name"].as_str().ok_or("no name (or values)")?;
                self.set_named(name, &req["value"])
            }
            "com_ports" => {
                let mut list: Vec<Value> = Vec::new();
                if self.mcus_expected {
                    list.push(json!({"port": 1, "via": "out MCU"}));
                }
                for n in tty::available() {
                    list.push(json!({"port": n, "via": tty::find(n)}));
                }
                Ok(json!({"ports": list}))
            }
            "com_config" if self.com_on_tty(req) => self.tty.config(com_port(req), req),
            "com_send" if self.com_on_tty(req) => {
                let data = ports::bytes(req)?;
                self.tty.send(com_port(req), &data)?;
                Ok(json!({"bytes": data.len()}))
            }
            "com_rts" if self.com_on_tty(req) => {
                self.tty.rts(com_port(req), req["on"].as_bool().ok_or("no on")?)?;
                Ok(json!({}))
            }
            "com_config" => {
                let pk = ports::com_config(req)?;
                self.link("out")?.send(ports::PIPE, &pk)?;
                Ok(json!({"sent": state::hex(&pk.encode())}))
            }
            "com_send" => {
                let data = ports::bytes(req)?;
                let l = self.link("out")?;
                for pk in ports::com_send(&data) {
                    l.send(ports::PIPE, &pk)?;
                }
                Ok(json!({"bytes": data.len()}))
            }
            "com_rts" => {
                let on = req["on"].as_bool().ok_or("no on")?;
                self.link("out")?.send(ports::PIPE, &ports::com_rts(on))?;
                Ok(json!({}))
            }
            "ir_send" => {
                let (l, t) = self.ir_target(req)?;
                let minr = req["min_repeat"].as_u64().unwrap_or(1) as u8;
                let code = if let Some(short) = req["code"].as_str() {
                    let toggle = self.rc5_toggle.fetch_xor(true, std::sync::atomic::Ordering::Relaxed);
                    let ir = irproto::encode(short, toggle)?;
                    ports::ir_us(t, ir.freq, &ir.header_us, &ir.repeat_us, minr.max(ir.min_repeat))?
                } else if let Some(pr) = req["pronto"].as_str() {
                    ports::ir_pronto(t, pr, minr)?
                } else {
                    let list = |k: &str| -> Vec<f64> { req[k].as_array().map(|a| a.iter().filter_map(|v| v.as_f64()).collect()).unwrap_or_default() };
                    ports::ir_us(t, req["freq"].as_f64().unwrap_or(38000.0), &list("header_us"), &list("repeat_us"), minr)?
                };
                let hold = req["hold"].as_bool().unwrap_or(false);
                let sent = state::hex(&code.packet.encode());
                let ms = code.min_time.as_millis() as u64;
                self.ir_queue(l, t, irq::Job::Play { code, hold })?;
                Ok(json!({"sent": sent, "hold": hold, "min_ms": ms}))
            }
            "irc" => {
                // Commands to the c3-linux IR controller firmware of the
                // DMPS3 (irc-fw). The reply comes as an "irc" event.
                if self.iop_expected {
                    return Err("irc: only the DMPS3 IR controller".into());
                }
                let on = req["value"].as_bool().map(|b| b as u8);
                let (sub, arg) = match req["op"].as_str().unwrap_or("info") {
                    // Subs from 0x11: the stock firmware ignores them.
                    "info" => (0x11, None),
                    "mark_low" => (0x12, Some(on.ok_or("irc mark_low: no value")?)),
                    "raw" => (0x13, Some(on.ok_or("irc raw: no value")?)),
                    "reports" => (0x14, Some(on.ok_or("irc reports: no value")?)),
                    "status" => (ircfw::SUB_STATUS, None),
                    "reset" => (ircfw::SUB_RESET, None),
                    "rollback" => (ircfw::SUB_ROLLBACK, None),
                    "update" => return self.irc_update(req),
                    op => return Err(format!("irc: unknown op {:?} (info, mark_low, raw, reports, status, reset, rollback, update)", op)),
                };
                let pk = ports::irc_command(sub, arg);
                self.link("out")?.send(ports::PIPE, &pk)?;
                Ok(json!({"sent": state::hex(&pk.encode())}))
            }
            "ir_stop" => {
                let (l, t) = self.ir_target(req)?;
                self.ir_queue(l, t, irq::Job::Stop)?;
                Ok(json!({}))
            }
            "ir_serial" => {
                let (l, t) = self.ir_target(req)?;
                let data = ports::bytes(req)?;
                for pk in ports::ir_serial(t, req, &data)? {
                    l.send(ports::PIPE, &pk)?;
                }
                Ok(json!({"bytes": data.len()}))
            }
            "relay" => {
                let n = req["n"].as_u64().ok_or("no n")? as u8;
                let on = req["on"].as_bool().ok_or("no on")?;
                self.iop_check()?;
                self.link("iop")?.send(2, &iop::relay(n, on)?)?;
                self.relays.lock().unwrap()[(n - 1) as usize] = on;
                self.publish(json!({"ev": "relay", "n": n, "on": on}));
                Ok(json!({}))
            }
            "relays" => Ok(json!({"relays": *self.relays.lock().unwrap()})),
            "versiport_mode" | "versiport_set" | "versiport_pullup" => {
                let n = req["n"].as_u64().ok_or("no n")? as u8;
                let pk = match cmd {
                    "versiport_mode" => iop::versiport_mode(n, req["mode"].as_str().ok_or("no mode")?)?,
                    "versiport_set" => iop::versiport_out(n, req["on"].as_bool().ok_or("no on")?)?,
                    _ => iop::versiport_pullup(n, req["on"].as_bool().ok_or("no on")?)?,
                };
                self.iop_check()?;
                self.link("iop")?.send(2, &pk)?;
                Ok(json!({"sent": state::hex(&pk.encode())}))
            }
            "versiports" => {
                let st = self.state.lock().unwrap();
                let ids = st.ids.get(&format!("iop/2/{:02x}", iop::ID_VERSIPORT));
                let list: Vec<Value> = (1..=iop::VERSIPORTS)
                    .map(|n| {
                        let j = 0x60 + (n - 1) as u16;
                        json!({"n": n,
                               "digital": ids.and_then(|x| x.digital.get(&j)),
                               "analog": ids.and_then(|x| x.analog.get(&j))})
                    })
                    .collect();
                Ok(json!({"versiports": list}))
            }
            "cnet_cmd" => {
                // Cresnet master command on OUT pipe 3: W0 code, W1 transaction, u16 length, body.
                let code = req["code"].as_u64().ok_or("no code")? as u16;
                let body = if req["hex"].is_null() && req["text"].is_null() { Vec::new() } else { ports::bytes(req)? };
                let tx = self.cnet_tx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut d = Vec::with_capacity(body.len() + 6);
                d.extend(code.to_le_bytes());
                d.extend(tx.to_le_bytes());
                d.extend((body.len() as u16).to_le_bytes());
                d.extend(&body);
                let (l, pipe) = self.cnet_link()?;
                l.send_raw(pipe, d.clone())?;
                Ok(json!({"sent": state::hex(&d), "tx": tx}))
            }
            "cnet_send" => {
                // A raw Cresnet packet onto the bus: FFFF, transaction, packet.
                let pkt = ports::bytes(req)?;
                if pkt.len() < 3 || pkt[1] as usize + 2 != pkt.len() {
                    return Err("hex must be one Cresnet packet [id][len][type][payload]".into());
                }
                let tx = self.cnet_tx.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let mut d = vec![0xff, 0xff];
                d.extend(tx.to_le_bytes());
                d.extend(&pkt);
                let (l, pipe) = self.cnet_link()?;
                l.send_raw(pipe, d.clone())?;
                Ok(json!({"sent": state::hex(&d), "tx": tx}))
            }
            "startup_volume" => {
                let o = output(req)?;
                let mut set = self.settings.lock().unwrap();
                match &req["value"] {
                    Value::Null => {
                        set.startup_volume.remove(o);
                    }
                    v => {
                        // dB, kept in 0.1 dB as the MCU takes it.
                        let v = v.as_f64().map(|f| (f * 10.0).round() as i64).filter(|v| (-800..=100).contains(v)).ok_or("value must be -80.0..10.0 (dB) or null")?;
                        set.startup_volume.insert(o.into(), v as i32);
                    }
                }
                set.save();
                Ok(json!({"startup_volume": startup_db(&set.startup_volume)}))
            }
            "preset_save" => {
                let key = preset_key(req)?;
                let vals: BTreeMap<String, Value> = self
                    .preset_signals(output(req)?)
                    .into_iter()
                    .filter_map(|sig| {
                        let v = self.named_value(sig);
                        (!v.is_null()).then(|| (sig.name.clone(), v))
                    })
                    .collect();
                let n = vals.len();
                let mut set = self.settings.lock().unwrap();
                set.presets.insert(key.clone(), settings::mark_preset(vals));
                set.save();
                Ok(json!({"preset": key, "signals": n}))
            }
            "preset_recall" => {
                let key = preset_key(req)?;
                let vals = self.settings.lock().unwrap().presets.get(&key).cloned().ok_or_else(|| format!("preset {} is empty", key))?;
                let vals = settings::preset_values(vals);
                // Write only what differs, the master volume last.
                let mut changed = 0;
                let mut errors = Vec::new();
                let (last, first): (Vec<_>, Vec<_>) = vals.iter().partition(|(k, _)| k.ends_with(".master_volume"));
                for (name, v) in first.into_iter().chain(last) {
                    let Some(sig) = self.joins.get(name) else { continue };
                    if self.named_value(sig) == *v {
                        continue;
                    }
                    match self.set_named(name, v) {
                        Ok(_) => changed += 1,
                        Err(e) => errors.push(e),
                    }
                }
                Ok(json!({"preset": key, "changed": changed, "errors": errors}))
            }
            "preset_clear" => {
                let key = preset_key(req)?;
                let mut set = self.settings.lock().unwrap();
                set.presets.remove(&key);
                set.save();
                Ok(json!({}))
            }
            "presets" => {
                let set = self.settings.lock().unwrap();
                let list: BTreeMap<&String, usize> = set.presets.iter().map(|(k, v)| (k, settings::preset_values(v.clone()).len())).collect();
                Ok(json!({"presets": list, "startup_volume": startup_db(&set.startup_volume)}))
            }
            "edid_get" => {
                let sig = self.edid_signal(req)?;
                let raw = match self.named_value(sig) {
                    Value::String(h) => ports::bytes(&json!({"hex": h}))?,
                    _ => return Err("no EDID reported yet".into()),
                };
                let (e, version, flags, name) = edid::parse(&raw).ok_or("the reported block is not an EDID")?;
                Ok(json!({"edid": state::hex(&e), "version": version, "error_flags": flags,
                          "errors": edid::errors(flags), "edid_name": name}))
            }
            "edid_set" => {
                // An EDID (hex) or a copy of the display EDID of an output.
                let sig = self.edid_signal(req)?;
                let e = match req["from"].as_str() {
                    Some(o @ ("hdmi-out" | "dm-out")) => {
                        let s = self.joins.get(if o == "hdmi-out" { "sink.hdmi.edid" } else { "sink.dm.edid" }).ok_or("no sink EDID signal")?;
                        match self.named_value(s) {
                            Value::String(h) if !h.is_empty() => ports::bytes(&json!({"hex": h}))?,
                            _ => return Err(format!("no display EDID on {}", o)),
                        }
                    }
                    Some(o) => return Err(format!("from must be hdmi-out or dm-out, not {:?}", o)),
                    None => ports::bytes(req)?,
                };
                let name = req["edid_name"].as_str().unwrap_or("");
                let b = edid::block(&e, name, req["mismatch"].as_u64().unwrap_or(2) as u8)?;
                let l = self.link("in")?;
                for pk in serial_packets(sig.id, 206, &b) {
                    l.send(sig.pipe, &pk)?;
                }
                Ok(json!({"bytes": b.len()}))
            }
            "msg" => {
                let on = req["on"].as_bool().ok_or("no on")?;
                self.fault("user message", on);
                Ok(json!({"faults": self.faults.lock().unwrap().iter().cloned().collect::<Vec<_>>()}))
            }
            other => Err(format!("unknown cmd {:?}", other)),
        }
    }
}

fn client(d: Arc<Daemon>, stream: UnixStream) {
    let mut out = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    for line in BufReader::new(stream).lines() {
        let Ok(line) = line else { return };
        if line.trim().is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(&line) {
            Ok(v) => v,
            Err(e) => {
                let _ = writeln!(out, "{}", json!({"ok": false, "error": e.to_string()}));
                continue;
            }
        };
        trace!("req {}", line.chars().take(160).collect::<String>());
        if req["cmd"] == "inject" {
            // Test: one packet as if the MCU had sent it.
            let reply = match inject_packet(&d, &req) {
                Ok(e) => {
                    d.handle_event(e);
                    json!({"ok": true})
                }
                Err(e) => json!({"ok": false, "error": e}),
            };
            if writeln!(out, "{}", reply).is_err() {
                return;
            }
            continue;
        }
        if req["cmd"] == "subscribe" {
            let (tx, rx) = mpsc::channel::<String>();
            d.subscribers.lock().unwrap().push(tx);
            let _ = writeln!(out, "{}", json!({"ok": true, "subscribed": true}));
            for ev in rx {
                if writeln!(out, "{}", ev).is_err() {
                    break;
                }
            }
            return;
        }
        let reply = match d.request(&req) {
            Ok(mut v) => {
                v["ok"] = json!(true);
                v
            }
            Err(e) => json!({"ok": false, "error": e}),
        };
        if writeln!(out, "{}", reply).is_err() {
            return;
        }
    }
}

/// The reply of an MCU console with "\n" line ends: the MCUs end most
/// lines with "\r" only, which a terminal shows as one line over the other.
fn console_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n").trim_start_matches('\n').to_string()
}

/// The start-up volumes in dB (the settings keep 0.1 dB).
fn startup_db(m: &BTreeMap<String, i32>) -> Value {
    json!(m.iter().map(|(k, v)| (k.clone(), *v as f64 / 10.0)).collect::<BTreeMap<String, f64>>())
}

/// The packet of an inject request: {"cmd":"inject","mcu":"in","pipe":2,"hex":"1403000300"}.
fn inject_packet(d: &Daemon, req: &Value) -> Result<Event, String> {
    let role = d.link(req["mcu"].as_str().ok_or("no mcu")?)?.role;
    let pipe = req["pipe"].as_u64().unwrap_or(1) as u8;
    let h = req["hex"].as_str().ok_or("no hex")?.replace(' ', "");
    let b: Vec<u8> = (0..h.len() / 2).map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16)).collect::<Result<_, _>>().map_err(|e| e.to_string())?;
    if b.len() < 3 || b[1] as usize + 2 != b.len() {
        return Err("hex: one packet [id][len][type][payload]".into());
    }
    Ok(Event::Packet(role, pipe, Packet::new(b[0], b[2], &b[3..])))
}

fn serve(path: &str, group: Option<&str>) -> i32 {
    let profiles = board::profiles();
    eprintln!(
        "c3hwd: board {:?}, profiles {:?}, MCUs expected: {}, I/O processor expected: {}",
        board::model(),
        profiles,
        board::is_dmps3(),
        board::is_cp3()
    );
    let links = vec![Link::new(Role::In), Link::new(Role::Out), Link::new(Role::Iop)];
    let d = Arc::new(Daemon {
        links: links.clone(),
        state: Mutex::new(State::default()),
        subscribers: Mutex::new(Vec::new()),
        rcon: Mutex::new(Vec::new()),
        settings: Mutex::new(Settings::load()),
        in_restore: Mutex::new(audio::Restore::default()),
        save_waits: std::sync::atomic::AtomicBool::new(false),
        knob_acc: Mutex::new((0, Instant::now())),
        commanded: Mutex::new(HashMap::new()),
        sent: Mutex::new(State::default()),
        fan: Mutex::new(None),
        faults: Mutex::new(BTreeSet::new()),
        msg_on: Mutex::new(None),
        started: Instant::now(),
        cnet_tx: std::sync::atomic::AtomicU16::new(1),
        mcus_expected: board::is_dmps3(),
        tty: tty::Ports::default(),
        iop_expected: board::is_cp3(),
        iop_ready: std::sync::atomic::AtomicBool::new(false),
        iop_missed: std::sync::atomic::AtomicU32::new(0),
        relays: Mutex::new([false; iop::RELAYS as usize]),
        ir_queues: Mutex::new(HashMap::new()),
        rc5_toggle: std::sync::atomic::AtomicBool::new(false),
        ir_raw: Mutex::new((0, Vec::new())),
        irc_wait: Mutex::new(None),
        joins: {
            let (m, errs, files) = joinmap::JoinMap::load_layers(&profiles);
            for e in errs.iter().take(20) {
                eprintln!("c3hwd: joinmap: {}", e);
            }
            if files.is_empty() {
                eprintln!("c3hwd: no signal table for this board: no named signals");
            } else {
                eprintln!("c3hwd: {} named signals from {}", m.signals.len(), files.join(", "));
            }
            m
        },
    });
    thread::spawn(|| leds::start_until_ready(500));
    leds::oneshot("net", 250);
    d.fault("user message", false);
    let (tx, rx) = mpsc::channel();
    for l in &links {
        l.start(tx.clone());
    }
    let de = Arc::clone(&d);
    thread::spawn(move || {
        for e in rx {
            de.handle_event(e);
        }
    });
    // A link that never comes up is a fault after 30 s.
    let dw = Arc::clone(&d);
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(30));
        for (r, expected) in [("in", dw.mcus_expected), ("out", dw.mcus_expected), ("iop", dw.iop_expected)] {
            let up = dw.state.lock().unwrap().links.get(r).map(|s| s.starts_with("up")).unwrap_or(false);
            if !up && expected {
                dw.fault(&format!("{} MCU link down", r), true);
            }
        }
        let _ = dw.started;
    });
    // IOP heartbeat: every 30 s. Three beats without an ack are a fault.
    let dh = Arc::clone(&d);
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(iop::HEARTBEAT_S));
        if !dh.iop_ready.load(std::sync::atomic::Ordering::SeqCst) {
            continue;
        }
        let missed = dh.iop_missed.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        if missed >= 3 {
            dh.fault("IOP heartbeat", true);
        }
        if let Ok(l) = dh.link("iop") {
            let _ = l.send(2, &iop::heartbeat());
        }
    });
    // Receive events of the COM ports on Linux serial devices.
    let dt = Arc::clone(&d);
    d.tty.set_publisher(Arc::new(move |ev| dt.publish(ev)));
    // USB devices that c3hwd does not use and that have no driver (a model
    // with more controllers than its family): log each one once.
    thread::spawn(move || {
        let mut seen = BTreeSet::new();
        loop {
            thread::sleep(Duration::from_secs(30));
            for dev in usb::scan() {
                if dev.is_new() && seen.insert(dev.key()) {
                    eprintln!("c3hwd: USB device not in use: {}", dev.describe());
                }
            }
        }
    });
    // USB HID devices on the rear ports.
    let dh = Arc::clone(&d);
    thread::spawn(move || hid::run(move |ev| dh.publish(ev)));
    // SW-R: restart the program (Node-RED), the start LED blinks until it
    // runs again.
    let db = Arc::clone(&d);
    thread::spawn(move || {
        let busy = Arc::new(std::sync::atomic::AtomicBool::new(false));
        buttons::run(move || {
            db.publish(json!({"ev": "button", "name": "sw-reset"}));
            if busy.swap(true, std::sync::atomic::Ordering::SeqCst) {
                return;
            }
            let busy = Arc::clone(&busy);
            thread::spawn(move || {
                eprintln!("c3hwd: SW-R: restarting node-red");
                leds::blink(leds::start_led(), 250, 250);
                let _ = std::process::Command::new("rc-service").args(["node-red", "restart"]).status();
                leds::start_until_ready(250);
                busy.store(false, std::sync::atomic::Ordering::SeqCst);
            });
        });
    });
    let df = Arc::clone(&d);
    thread::spawn(move || {
        fan::run(
            board::is_dmps3(),
            move |st| {
                df.fault("fan", st.fault.is_some());
                let mut ev = serde_json::to_value(&st).unwrap_or(json!({}));
                ev["ev"] = json!("fan");
                *df.fan.lock().unwrap() = Some(st);
                df.publish(ev);
            },
        );
    });
    let _ = std::fs::remove_file(path);
    let listener = match UnixListener::bind(path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("c3hwd: bind {}: {}", path, e);
            return 1;
        }
    };
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o660));
    if let Some(g) = group {
        let _ = std::process::Command::new("chgrp").arg(g).arg(path).status();
    }
    eprintln!("c3hwd: listening on {}", path);
    for s in listener.incoming().flatten() {
        let dc = Arc::clone(&d);
        thread::spawn(move || client(dc, s));
    }
    0
}

fn probe() -> i32 {
    let m = link::find();
    for (r, mode, info) in &m {
        println!(
            "{:<4} {:04x}:{:04x} bus {} addr {} mode {}",
            r.map(|r| r.name()).unwrap_or("?"),
            info.vendor_id(),
            info.product_id(),
            info.bus_number(),
            info.device_address(),
            mode
        );
    }
    if m.is_empty() {
        println!("no MCU found");
        1
    } else {
        0
    }
}

fn rcon_direct(mcu: &str, line: &str) -> i32 {
    let role = match mcu {
        "in" => Role::In,
        "out" => Role::Out,
        _ => return 2,
    };
    let l = Link::new(role);
    let (tx, rx) = mpsc::channel();
    l.start(tx);
    let end = Instant::now() + Duration::from_secs(6);
    let mut sent = false;
    let mut text = String::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left.min(Duration::from_millis(200))) {
            Ok(Event::Up(..)) if !sent => {
                sent = l.send(1, &Packet::rcon(line)).is_ok();
            }
            Ok(Event::Packet(_, _, p)) if p.ptype == cresnet::T_RCON => {
                text.push_str(&String::from_utf8_lossy(p.payload.get(1..).unwrap_or(&[])));
                if text.trim_end().ends_with('>') {
                    break;
                }
            }
            _ => {}
        }
    }
    println!("{}", text.replace('\r', ""));
    if text.is_empty() {
        1
    } else {
        0
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let code = match a.get(1).map(String::as_str) {
        Some("serve") => serve(a.get(2).map(String::as_str).unwrap_or("/run/c3hwd.sock"), a.get(3).map(String::as_str)),
        Some("probe") => probe(),
        Some("usb") => {
            for dev in usb::scan() {
                println!("{} {} -> {}", if dev.is_new() { "new " } else { "    " }, dev.describe(), dev.user());
            }
            0
        }
        Some("rcon") if a.len() >= 4 => rcon_direct(&a[2], &a[3..].join(" ")),
        Some("watch") => tools::watch(&a[2..]),
        Some("joins") => tools::joins(&a[2..]),
        Some("trace") => tools::trace(&a[2..]),
        Some("signals") => tools::signals(&a[2..]),
        Some("console") => tools::console(&a[2..]),
        Some("irc") => tools::irc(&a[2..]),
        _ => {
            eprintln!("usage: c3hwd serve [SOCKET] [GROUP] | probe | usb | rcon <in|out> \"CMD\" | watch [FILTER] | joins [FILTER] [--tsv] | signals [PATTERN] [--all] | trace [on|off] | console <in|out|iop> LINE | irc [status|update [DIR]|rollback|reset]");
            eprintln!("{}", tools::FILTER_HELP);
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn console_line_ends() {
        assert_eq!(console_lines("\rHELP - a\r  b\r\r\nDM-IN>"), "HELP - a\n  b\n\nDM-IN>");
        assert_eq!(console_lines("VER\r\nX>"), "VER\nX>");
    }

    #[test]
    fn serial_split() {
        let one = serial_packets(5, 0xce, b"ab");
        assert_eq!(one.len(), 1);
        assert_eq!(one[0].payload, vec![0x00, 0xce, 3, b'a', b'b']);
        let big = serial_packets(5, 0xce, &[7u8; 300]);
        let flags: Vec<u8> = big.iter().map(|p| p.payload[2]).collect();
        assert_eq!(flags, vec![1, 0, 2]);
        assert_eq!(big.iter().map(|p| p.payload.len() - 3).sum::<usize>(), 300);
    }
}
