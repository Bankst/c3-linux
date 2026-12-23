// SPDX-License-Identifier: GPL-2.0-or-later
//! The USB link to one MCU ("IO Processor").
//!
//! DMPS3: two MCUs, USB 14be:001d, bulk pipes 1-3. A supervisor thread finds
//! the MCU of its role (string descriptor 3: "0" = IN, "1" = OUT), claims
//! interface 0, starts one reader thread per IN pipe (0x81, 0x82, 0x83),
//! sends the update request and waits.
//! CP3 family (CP3N): one I/O processor, USB 14be:0019 (role "iop"),
//! interrupt pipes 1 and 2, bulk IN 3 (log lines). Pipe 1 = Cresnet master
//! commands, pipe 2 = peripherals. Nothing goes to it before the slot map
//! (the daemon sends it): packets to unmapped IDs reach the relays.
//! When a reader stops (the MCU was reset or left the bus), the link drops
//! and the supervisor looks for the MCU again.

use crate::cresnet::{Decoder, Packet};
use futures_lite::future::block_on;
use nusb::transfer::RequestBuffer;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const VID: u16 = 0x14BE;
pub const PID_APP: u16 = 0x001D;
pub const PID_BTL: u16 = 0x0009;
pub const PID_IOP: u16 = 0x0019;
const TIMEOUT: Duration = Duration::from_millis(500);
/// Minimum gap between two packets to one MCU. Back-to-back packets (for
/// example the on and off of a pulse) were sometimes lost.
pub const GAP: Duration = Duration::from_millis(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    In,
    Out,
    Iop,
}

impl Role {
    pub fn from_name(s: &str) -> Option<Role> {
        match s {
            "in" => Some(Role::In),
            "out" => Some(Role::Out),
            "iop" => Some(Role::Iop),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Role::In => "in",
            Role::Out => "out",
            Role::Iop => "iop",
        }
    }
    fn number(self) -> &'static str {
        match self {
            Role::In => "0",
            Role::Out => "1",
            Role::Iop => "-",
        }
    }
}

pub enum Event {
    Up(Role, String),
    Down(Role),
    Packet(Role, u8, Packet),
    /// A join packet that went to the MCU (for the log of both directions).
    Sent(Role, u8, Packet),
}

/// A packet that carries joins: digital, analog or serial.
fn is_join_packet(p: &Packet) -> bool {
    use crate::cresnet::{T_ANALOG_ALT, T_DIGITAL, T_DIGITAL_ALT, T_SERIAL};
    [T_DIGITAL, T_DIGITAL_ALT, T_ANALOG_ALT, T_SERIAL].contains(&p.ptype)
}

pub struct Link {
    pub role: Role,
    iface: Mutex<Option<nusb::Interface>>,
    /// The time of the last packet. The lock also serializes the senders.
    last: Mutex<Instant>,
    /// Analog values that wait to go out: (pipe, id, [(join, value)]).
    /// A newer value of a join replaces a waiting one (merge_analog).
    pending: Mutex<Vec<(u8, u8, Vec<(u16, i32)>)>>,
    wake: Condvar,
    /// Held while the waiting values and a packet go out, so that a packet
    /// never passes analog values that were sent before it.
    order: Mutex<()>,
    /// The daemon gets the join packets that went out (Event::Sent).
    events: Mutex<Option<Sender<Event>>>,
}

/// Puts analog values into the waiting list: into the entry of the same
/// pipe and ID, where a newer value of a join replaces the older one.
pub fn merge_analog(pending: &mut Vec<(u8, u8, Vec<(u16, i32)>)>, pipe: u8, id: u8, pairs: &[(u16, i32)]) {
    let i = match pending.iter().position(|(p, d, _)| *p == pipe && *d == id) {
        Some(i) => i,
        None => {
            pending.push((pipe, id, Vec::new()));
            pending.len() - 1
        }
    };
    let list = &mut pending[i].2;
    for &(j, v) in pairs {
        match list.iter_mut().find(|(k, _)| *k == j) {
            Some(e) => e.1 = v,
            None => list.push((j, v)),
        }
    }
}

pub fn string_desc(dev: &nusb::Device, index: u8) -> String {
    let lang = dev
        .get_string_descriptor_supported_languages(TIMEOUT)
        .ok()
        .and_then(|mut l| l.next())
        .unwrap_or(0x0409);
    dev.get_string_descriptor(index, lang, TIMEOUT).unwrap_or_else(|_| "?".into())
}

/// The MCUs on the bus: (role or None, mode string, device info).
pub fn find() -> Vec<(Option<Role>, String, nusb::DeviceInfo)> {
    let mut v = Vec::new();
    let Ok(list) = nusb::list_devices() else { return v };
    for info in list.filter(|d| d.vendor_id() == VID && [PID_APP, PID_BTL, PID_IOP].contains(&d.product_id())) {
        if info.product_id() == PID_IOP {
            v.push((Some(Role::Iop), "app".to_string(), info));
            continue;
        }
        let (num, mode) = match info.open() {
            Ok(dev) => (string_desc(&dev, 3), string_desc(&dev, 4)),
            Err(_) => ("?".into(), "?".into()),
        };
        let role = match num.trim() {
            "0" => Some(Role::In),
            "1" => Some(Role::Out),
            _ => None,
        };
        v.push((role, mode, info));
    }
    v
}

impl Link {
    pub fn new(role: Role) -> Arc<Link> {
        let link = Arc::new(Link {
            role,
            iface: Mutex::new(None),
            last: Mutex::new(Instant::now()),
            pending: Mutex::new(Vec::new()),
            wake: Condvar::new(),
            order: Mutex::new(()),
            events: Mutex::new(None),
        });
        // The sender of the waiting analog values.
        let l = Arc::clone(&link);
        thread::spawn(move || loop {
            {
                let mut p = l.pending.lock().unwrap();
                while p.is_empty() {
                    p = l.wake.wait(p).unwrap();
                }
            }
            let _o = l.order.lock().unwrap();
            if let Err(e) = l.drain() {
                eprintln!("c3hwd: {} MCU: analog send: {}", l.role.name(), e);
            }
        });
        link
    }

    /// Analog values to one ID: they wait in a list and go out in order,
    /// one packet per 20 ms. A newer value of a join that still waits
    /// replaces the older one, so a fast client (a knob, a slider) does not
    /// build a queue. Returns at once. Errors of the send go to the log.
    pub fn send_analog(&self, pipe: u8, id: u8, pairs: &[(u16, i32)]) -> Result<(), String> {
        if self.iface.lock().unwrap().is_none() {
            return Err(format!("{} MCU not connected", self.role.name()));
        }
        merge_analog(&mut self.pending.lock().unwrap(), pipe, id, pairs);
        self.wake.notify_one();
        Ok(())
    }

    /// Sends the waiting analog values, up to 16 joins per packet. The
    /// caller holds `order`.
    fn drain(&self) -> Result<(), String> {
        loop {
            let next = {
                let mut p = self.pending.lock().unwrap();
                if p.is_empty() {
                    return Ok(());
                }
                let (pipe, id, list) = &mut p[0];
                let (pipe, id) = (*pipe, *id);
                let take: Vec<(u16, i32)> = list.drain(..list.len().min(16)).collect();
                if list.is_empty() {
                    p.remove(0);
                }
                (pipe, id, take)
            };
            let p = crate::cresnet::analog(next.1, &next.2);
            self.transmit(next.0, p.encode())?;
            self.sent(next.0, p);
        }
    }


    /// Sends one packet on OUT pipe 1..3 (DMPS3: bulk, with a zero-length
    /// packet when the length is a multiple of 64. IOP: interrupt pipes 1-2).
    pub fn send(&self, pipe: u8, p: &Packet) -> Result<(), String> {
        // The daemon gets the join packets in the order that they went out.
        let _o = self.order.lock().unwrap();
        self.send_ordered(pipe, p.encode())?;
        if is_join_packet(p) {
            self.sent(pipe, p.clone());
        }
        Ok(())
    }

    /// Tells the daemon about a join packet that went out.
    fn sent(&self, pipe: u8, p: Packet) {
        if let Some(tx) = self.events.lock().unwrap().as_ref() {
            let _ = tx.send(Event::Sent(self.role, pipe, p));
        }
    }

    /// Sends raw bytes as one transfer (also the Cresnet command framing).
    /// The waiting analog values go first.
    pub fn send_raw(&self, pipe: u8, data: Vec<u8>) -> Result<(), String> {
        let _o = self.order.lock().unwrap();
        self.send_ordered(pipe, data)
    }

    /// The caller holds `order`.
    fn send_ordered(&self, pipe: u8, data: Vec<u8>) -> Result<(), String> {
        if let Err(e) = self.drain() {
            eprintln!("c3hwd: {} MCU: analog send: {}", self.role.name(), e);
        }
        self.transmit(pipe, data)
    }

    fn transmit(&self, pipe: u8, data: Vec<u8>) -> Result<(), String> {
        let iface = self.iface.lock().unwrap().clone().ok_or_else(|| format!("{} MCU not connected", self.role.name()))?;
        let iop = self.role == Role::Iop;
        if !(1..=if iop { 2 } else { 3 }).contains(&pipe) {
            return Err(format!("bad pipe {}", pipe));
        }
        let zlp = !iop && data.len() % 64 == 0;
        let data_copy = if crate::trace::on() { data.clone() } else { Vec::new() };
        let mut last = self.last.lock().unwrap();
        let since = last.elapsed();
        if since < GAP {
            std::thread::sleep(GAP - since);
        }
        let r = if iop { block_on(iface.interrupt_out(pipe, data)).status } else { block_on(iface.bulk_out(pipe, data)).status };
        r.map_err(|e| format!("out {}: {}", pipe, e))?;
        if zlp {
            block_on(iface.bulk_out(pipe, Vec::new())).status.map_err(|e| format!("zlp {}: {}", pipe, e))?;
        }
        *last = Instant::now();
        crate::trace!("tx {}/{} {}", self.role.name(), pipe, crate::state::hex(&data_copy));
        Ok(())
    }

    /// Starts the supervisor thread.
    pub fn start(self: &Arc<Self>, tx: Sender<Event>) {
        *self.events.lock().unwrap() = Some(tx.clone());
        let link = Arc::clone(self);
        thread::spawn(move || loop {
            let Some((_, mode, info)) = find().into_iter().find(|(r, _, _)| *r == Some(link.role)) else {
                thread::sleep(Duration::from_secs(1));
                continue;
            };
            let iface = match info.open().and_then(|d| d.detach_and_claim_interface(0)) {
                Ok(i) => i,
                Err(e) => {
                    eprintln!("c3hwd: {} MCU: claim failed: {}", link.role.name(), e);
                    thread::sleep(Duration::from_secs(2));
                    continue;
                }
            };
            let alive = Arc::new(AtomicBool::new(true));
            let iop = link.role == Role::Iop;
            for ep in [0x81u8, 0x82, 0x83] {
                reader(iface.clone(), link.role, ep, iop && ep != 0x83, tx.clone(), Arc::clone(&alive));
            }
            *link.iface.lock().unwrap() = Some(iface);
            let _ = tx.send(Event::Up(link.role, mode));
            eprintln!("c3hwd: {} MCU (number {}) up", link.role.name(), link.role.number());
            // The IOP gets its start sequence from the daemon (slot map first).
            if !iop {
                let _ = link.send(1, &Packet::update_request());
            }
            while alive.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(300));
            }
            *link.iface.lock().unwrap() = None;
            link.pending.lock().unwrap().clear();
            let _ = tx.send(Event::Down(link.role));
            eprintln!("c3hwd: {} MCU down", link.role.name());
            thread::sleep(Duration::from_secs(1));
        });
    }
}

fn reader(iface: nusb::Interface, role: Role, ep: u8, interrupt: bool, tx: Sender<Event>, alive: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut q = if interrupt { iface.interrupt_in_queue(ep) } else { iface.bulk_in_queue(ep) };
        for _ in 0..4 {
            q.submit(RequestBuffer::new(512));
        }
        let mut dec = Decoder::default();
        while alive.load(Ordering::Relaxed) {
            let c = block_on(q.next_complete());
            if let Err(e) = c.status {
                eprintln!("c3hwd: {} ep {:02x}: {}", role.name(), ep, e);
                alive.store(false, Ordering::Relaxed);
                return;
            }
            for p in dec.push(&c.data) {
                if tx.send(Event::Packet(role, ep & 0x0f, p)).is_err() {
                    return;
                }
            }
            q.submit(RequestBuffer::reuse(c.data, 512));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analog_merge() {
        let mut p = Vec::new();
        merge_analog(&mut p, 1, 13, &[(319, -100), (337, -100)]);
        merge_analog(&mut p, 1, 13, &[(319, -130), (337, -130)]);
        merge_analog(&mut p, 1, 0, &[(2, 5)]);
        merge_analog(&mut p, 1, 13, &[(320, 7)]);
        assert_eq!(p, vec![(1, 13, vec![(319, -130), (337, -130), (320, 7)]), (1, 0, vec![(2, 5)])]);
    }
}
