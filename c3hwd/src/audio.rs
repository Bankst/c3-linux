// SPDX-License-Identifier: GPL-2.0-or-later
//! The audio output state of the DMPS3 IN MCU, written again after a start.
//!
//! At each start the MCU sets the output volumes and the levels of the
//! output mixes to -80 dB in its DSP, and mutes AUDIO OUT and HDMI/DM OUT
//! there. It then reports the join defaults (volume 0, level 0, HDMI/DM not
//! muted), which are not the state of the DSP. The outputs stay silent until
//! a host writes the joins.
//!
//! c3hwd keeps the last value of each join below and writes all of them
//! after a start. The microphone levels are not in the list: they stay at
//! -80 dB until a client writes them.

use crate::cresnet::{self, Packet};
use crate::state::IdState;
use serde_json::Value;
use std::collections::BTreeMap;

/// The wire value per signal name. A mute is 1 (muted) or 0.
pub type Values = BTreeMap<String, i32>;

enum Kind {
    /// A mute: the join pulses "on" and "off". "on" is also the feedback.
    Mute { on: u16, off: u16 },
    /// The master volume of an output of the start-up volume settings.
    Volume { join: u16, output: &'static str },
    /// The program level of an output mix. Wire 100 is 0 dB.
    Level { join: u16 },
}

/// In the order of the writes: the levels last, so that an output gets
/// sound only when its mutes and its volume are right.
const JOINS: [(&str, Kind); 11] = [
    ("mic.mute", Kind::Mute { on: 300, off: 301 }),
    ("out.analog.mute", Kind::Mute { on: 318, off: 319 }),
    ("out.analog.mic_mute", Kind::Mute { on: 326, off: 327 }),
    ("out.analog.source_mute", Kind::Mute { on: 328, off: 329 }),
    ("out.digital.mute", Kind::Mute { on: 330, off: 331 }),
    ("out.digital.mic_mute", Kind::Mute { on: 332, off: 333 }),
    ("out.digital.source_mute", Kind::Mute { on: 334, off: 335 }),
    ("out.analog.master_volume", Kind::Volume { join: 319, output: "analog" }),
    ("out.digital.master_volume", Kind::Volume { join: 337, output: "digital" }),
    ("out.analog.source_level", Kind::Level { join: 320 }),
    ("out.digital.source_level", Kind::Level { join: 340 }),
];

const LEVEL_0DB: i32 = 100;

/// The state of the restore for the present link to the IN MCU.
#[derive(Default)]
pub struct Restore {
    /// Changes at each link-up and link-down. A restore that waits for an
    /// older link sees that it is late.
    pub link: u32,
    /// The restore is done: from then on, reported changes are saved.
    pub done: bool,
    /// What clients wrote before and during the restore. It wins over saved
    /// values.
    pub written: Values,
    /// The packets of the restore that did not go out yet.
    own: Vec<Packet>,
    /// Client values that a packet of the restore replaced on the MCU.
    replaced: Values,
}

impl Restore {
    /// The link came up or went down. Returns the number of the new state.
    pub fn next_link(&mut self) -> u32 {
        *self = Restore { link: self.link.wrapping_add(1), ..Restore::default() };
        self.link
    }

    /// The packets of the restore go out now. From here on, reported changes
    /// are saved.
    pub fn start(&mut self, packets: &[Packet]) {
        self.own = packets.to_vec();
        self.done = true;
    }

    /// A packet to ID_AUDIO went out. The calls have the order of the
    /// packets. Returns the packets to send now: after the last packet of
    /// the restore, the client values that it replaced.
    pub fn sent(&mut self, p: &Packet) -> Vec<Packet> {
        if self.done && self.own.is_empty() {
            return Vec::new();
        }
        let Some(i) = self.own.iter().position(|o| o == p) else {
            for (name, v) in written(p) {
                self.written.insert(name.to_string(), v);
                self.replaced.remove(name);
            }
            return Vec::new();
        };
        self.own.remove(i);
        for (name, v) in written(p) {
            if let Some(client) = self.written.get(name).filter(|c| **c != v) {
                self.replaced.insert(name.to_string(), *client);
            }
        }
        if !self.own.is_empty() {
            return Vec::new();
        }
        self.own = packets(&std::mem::take(&mut self.replaced));
        self.own.clone()
    }

    /// A packet of the restore did not go out (an error of the link).
    pub fn not_sent(&mut self, p: &Packet) {
        self.own.retain(|o| o != p);
    }
}

fn signed(wire: u16) -> i32 {
    i32::from(wire as i16)
}

/// The value in an event of the state (State::apply), if it is one of JOINS.
pub fn reported_event(ev: &Value) -> Option<(&'static str, i32)> {
    if ev["mcu"] != "in" || ev["pipe"] != 1 || ev["id"] != cresnet::ID_AUDIO {
        return None;
    }
    let join = u16::try_from(ev["join"].as_u64()?).ok()?;
    let (digital, analog) = (ev["ev"] == "digital", ev["ev"] == "analog");
    JOINS.iter().find_map(|(name, kind)| match kind {
        Kind::Mute { on, .. } if digital && *on == join => Some((*name, i32::from(ev["value"].as_bool()?))),
        Kind::Volume { join: j, .. } | Kind::Level { join: j } if analog && *j == join => {
            Some((*name, signed(u16::try_from(ev["value"].as_u64()?).ok()?)))
        }
        _ => None,
    })
}

/// The values that a packet to ID_AUDIO writes.
pub fn written(p: &Packet) -> Vec<(&'static str, i32)> {
    let digital = p.digital_joins();
    let analog = p.analog_joins();
    let mut out = Vec::new();
    for (name, kind) in &JOINS {
        match kind {
            // The MCU sets the mute at the press and again at the release.
            Kind::Mute { on, off } => {
                for (j, _) in &digital {
                    if j == on {
                        out.push((*name, 1));
                    } else if j == off {
                        out.push((*name, 0));
                    }
                }
            }
            Kind::Volume { join, .. } | Kind::Level { join } => {
                out.extend(analog.iter().filter(|(j, _)| j == join).map(|(_, v)| (*name, signed(*v))));
            }
        }
    }
    out
}

/// The reported joins have the values of a started MCU: volumes and levels
/// 0, nothing muted. A join that is not reported, or that a client wrote
/// since then, does not count. AUDIO OUT does not count: the MCU starts with
/// it muted, but an older c3hwd unmuted it and wrote nothing else.
fn mcu_started(reported: &IdState, written: &Values) -> bool {
    JOINS.iter().filter(|(name, _)| *name != "out.analog.mute" && !written.contains_key(*name)).all(|(_, kind)| match kind {
        Kind::Mute { on, .. } => reported.digital.get(on) != Some(&true),
        Kind::Volume { join, .. } | Kind::Level { join } => reported.analog.get(join).map_or(true, |v| *v == 0),
    })
}

/// The values to write, from the reported state after the link-up.
///
/// The link also comes up when only c3hwd starts and the MCU did not. Then
/// the reported values are the real ones and stay: c3hwd does not clear a
/// mute or raise a level that a user set.
pub fn plan(reported: &IdState, saved: &Values, startup_volume: &BTreeMap<String, i32>, written: &Values) -> Values {
    let started = mcu_started(reported, written);
    let mut out = Values::new();
    for (name, kind) in &JOINS {
        let last = saved.get(*name).copied();
        let now = match kind {
            Kind::Mute { on, .. } => reported.digital.get(on).map(|v| i32::from(*v)),
            Kind::Volume { join, .. } | Kind::Level { join } => reported.analog.get(join).map(|v| signed(*v)),
        };
        let kept = if started { last } else { now.or(last) };
        let value = match kind {
            Kind::Mute { .. } => kept.or(Some(0)),
            Kind::Volume { output, .. } => startup_volume.get(*output).copied().or(kept).or(now),
            Kind::Level { .. } => kept.or(Some(LEVEL_0DB)),
        };
        if let Some(v) = written.get(*name).copied().or(value) {
            out.insert(name.to_string(), v);
        }
    }
    out
}

/// The packets that write the values.
pub fn packets(values: &Values) -> Vec<Packet> {
    let mut out = Vec::new();
    let mut analog = Vec::new();
    for (name, kind) in &JOINS {
        let Some(&v) = values.get(*name) else { continue };
        match kind {
            Kind::Mute { on, off } => {
                let join = if v != 0 { *on } else { *off };
                out.push(cresnet::digital(cresnet::ID_AUDIO, join, true));
                out.push(cresnet::digital(cresnet::ID_AUDIO, join, false));
            }
            Kind::Volume { join, .. } | Kind::Level { join } => analog.push((*join, v)),
        }
    }
    if !analog.is_empty() {
        out.push(cresnet::analog(cresnet::ID_AUDIO, &analog));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The joins that the MCU reports after a start.
    fn after_start() -> IdState {
        let mut s = IdState::default();
        s.digital.extend([(300, false), (318, true), (326, false), (328, false), (330, false), (332, false), (334, false)]);
        s.analog.extend([(319, 0), (320, 0), (337, 0), (340, 0)]);
        s
    }

    fn values(list: &[(&str, i32)]) -> Values {
        list.iter().map(|(k, v)| (k.to_string(), *v)).collect()
    }

    #[test]
    fn mcu_start_with_nothing_saved() {
        let p = plan(&after_start(), &Values::new(), &BTreeMap::new(), &Values::new());
        assert_eq!(p.len(), JOINS.len());
        assert_eq!(p["out.analog.source_level"], 100);
        assert_eq!(p["out.digital.source_level"], 100);
        assert_eq!(p["out.analog.master_volume"], 0);
        assert_eq!(p["out.analog.mute"], 0);
    }

    #[test]
    fn mcu_start_restores_the_saved_values() {
        let saved = values(&[("out.digital.mute", 1), ("mic.mute", 1), ("out.analog.master_volume", -300), ("out.digital.master_volume", -200), ("out.analog.source_level", -50)]);
        let startup = BTreeMap::from([("digital".to_string(), -400)]);
        let p = plan(&after_start(), &saved, &startup, &Values::new());
        assert_eq!(p["out.digital.mute"], 1);
        assert_eq!(p["mic.mute"], 1);
        assert_eq!(p["out.analog.mute"], 0);
        assert_eq!(p["out.analog.master_volume"], -300);
        assert_eq!(p["out.digital.master_volume"], -400);
        assert_eq!(p["out.analog.source_level"], -50);
        assert_eq!(p["out.digital.source_level"], 100);
    }

    #[test]
    fn c3hwd_start_keeps_the_reported_values() {
        let mut s = after_start();
        s.analog.extend([(320, -200i16 as u16), (319, -150i16 as u16)]);
        s.digital.insert(330, true);
        let saved = values(&[("out.analog.source_level", 100), ("out.analog.master_volume", 0), ("out.digital.mute", 0)]);
        let p = plan(&s, &saved, &BTreeMap::new(), &Values::new());
        assert_eq!(p["out.analog.source_level"], -200);
        assert_eq!(p["out.analog.master_volume"], -150);
        assert_eq!(p["out.digital.mute"], 1);
        assert_eq!(p["out.analog.mute"], 1);
        assert_eq!(p["out.digital.source_level"], 0);
    }

    #[test]
    fn a_mute_shows_that_the_mcu_did_not_start() {
        for join in [300, 326, 328, 330, 332, 334] {
            let mut s = after_start();
            s.digital.insert(join, true);
            let p = plan(&s, &Values::new(), &BTreeMap::new(), &Values::new());
            let (name, _) = JOINS.iter().find(|(_, k)| matches!(k, Kind::Mute { on, .. } if *on == join)).unwrap();
            assert_eq!(p[*name], 1, "{}", name);
            assert_eq!(p["out.analog.source_level"], 0);
            assert_eq!(p["out.digital.source_level"], 0);
        }
    }

    #[test]
    fn an_older_c3hwd_unmuted_only_audio_out() {
        let mut s = after_start();
        s.digital.insert(318, false);
        let p = plan(&s, &Values::new(), &BTreeMap::new(), &Values::new());
        assert_eq!(p["out.analog.source_level"], 100);
        assert_eq!(p["out.digital.source_level"], 100);
    }

    #[test]
    fn a_client_write_before_the_restore_wins() {
        let mut s = after_start();
        s.analog.insert(320, -100i16 as u16);
        let saved = values(&[("out.analog.source_level", 100), ("mic.mute", 1)]);
        let p = plan(&s, &saved, &BTreeMap::new(), &values(&[("out.analog.source_level", -100), ("out.digital.mute", 1)]));
        assert_eq!(p["out.analog.source_level"], -100);
        assert_eq!(p["out.digital.mute"], 1);
        // The MCU did start: the saved values, and AUDIO OUT not muted.
        assert_eq!(p["mic.mute"], 1);
        assert_eq!(p["out.analog.mute"], 0);
    }

    #[test]
    fn packets_have_the_levels_last() {
        let list = packets(&values(&[("out.analog.source_level", 100), ("out.analog.master_volume", -5), ("out.digital.mute", 0), ("mic.mute", 1)]));
        let digital: Vec<_> = list.iter().flat_map(|p| p.digital_joins()).collect();
        assert_eq!(digital, vec![(300, true), (300, false), (331, true), (331, false)]);
        assert_eq!(list[4].analog_joins(), vec![(319, -5i16 as u16), (320, 100)]);
        assert_eq!(list.len(), 5);
        let sent: Vec<_> = list.iter().flat_map(written).collect();
        // The press and the release of a pulse count.
        assert_eq!(sent, vec![("mic.mute", 1), ("mic.mute", 1), ("out.digital.mute", 0), ("out.digital.mute", 0), ("out.analog.master_volume", -5), ("out.analog.source_level", 100)]);
    }

    #[test]
    fn events() {
        let ev = |ev: &str, join: u16, value: Value| json!({"mcu": "in", "pipe": 1, "id": cresnet::ID_AUDIO, "ev": ev, "join": join, "value": value});
        assert_eq!(reported_event(&ev("analog", 320, json!(100))), Some(("out.analog.source_level", 100)));
        assert_eq!(reported_event(&ev("analog", 340, json!(0xfce0))), Some(("out.digital.source_level", -800)));
        assert_eq!(reported_event(&ev("digital", 330, json!(true))), Some(("out.digital.mute", 1)));
        // Join 319 is the analog volume and also the digital "mute off".
        assert_eq!(reported_event(&ev("analog", 319, json!(5))), Some(("out.analog.master_volume", 5)));
        assert_eq!(reported_event(&ev("digital", 319, json!(true))), None);
        assert_eq!(reported_event(&ev("analog", 321, json!(100))), None);
        let mut out = ev("analog", 320, json!(100));
        out["mcu"] = json!("out");
        assert_eq!(reported_event(&out), None);
    }

    #[test]
    fn a_new_link_resets_the_restore() {
        let mut r = Restore::default();
        let first = r.next_link();
        r.done = true;
        r.written.insert("mic.mute".into(), 1);
        assert_ne!(r.next_link(), first);
        assert!(!r.done && r.written.is_empty());
    }

    /// Runs the restore: `list` goes out, with client packets at the places.
    fn run(r: &mut Restore, list: &[Packet], client: &[(usize, Packet)]) -> Vec<Packet> {
        let mut again = Vec::new();
        r.start(list);
        for (i, p) in list.iter().enumerate() {
            for (_, c) in client.iter().filter(|(at, _)| *at == i) {
                assert!(r.sent(c).is_empty());
            }
            again = r.sent(p);
        }
        again
    }

    #[test]
    fn a_client_write_during_the_restore_goes_out_again() {
        let list = packets(&values(&[("out.digital.mute", 0), ("out.analog.master_volume", -300)]));
        let volume = |v: i32| cresnet::analog(cresnet::ID_AUDIO, &[(319, v)]);
        let mut r = Restore::default();
        let again = run(&mut r, &list, &[(0, volume(-100)), (1, volume(-50))]);
        assert_eq!(again.iter().flat_map(written).collect::<Vec<_>>(), vec![("out.analog.master_volume", -50)]);
        // It went out. Nothing is left, and later writes do not count.
        assert!(r.sent(&again[0]).is_empty());
        assert!(r.sent(&volume(-20)).is_empty());
        assert_eq!(r.written["out.analog.master_volume"], -50);

        // A mute between the press and the release: the release replaces it.
        let mut r = Restore::default();
        let again = run(&mut r, &list, &[(1, cresnet::digital(cresnet::ID_AUDIO, 330, true))]);
        assert_eq!(again.iter().flat_map(written).collect::<Vec<_>>(), vec![("out.digital.mute", 1), ("out.digital.mute", 1)]);
    }

    #[test]
    fn a_client_write_after_the_packet_of_the_restore_stays() {
        let list = packets(&values(&[("mic.mute", 0), ("out.digital.mute", 0)]));
        let mut r = Restore::default();
        let again = run(&mut r, &list, &[(2, cresnet::digital(cresnet::ID_AUDIO, 300, true))]);
        assert!(again.is_empty());
    }
}
