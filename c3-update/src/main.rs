// SPDX-License-Identifier: GPL-2.0-or-later
//! c3-update: A/B updates of the c3-linux card.
//!
//!   c3-update status              the slots and the slot state
//!   c3-update install <bundle>    write a signed bundle into the slot that
//!                                 does not run ("-": from stdin), then
//!                                 mark it to try at the next start
//!   c3-update install --reboot <bundle>   the same, then reboot
//!   c3-update confirm             after a start on a try slot: wait until
//!                                 the unit is healthy, then make the slot
//!                                 the good slot. If it is not healthy in
//!                                 5 minutes, reboot (U-Boot counts the
//!                                 starts and goes back after 3)
//!   c3-update mark-good           make the running slot the good slot now
//!   c3-update verify [--keys <dir>] <bundle|->   check the signature and
//!                                 the files of a bundle, with no write
//!
//! The card: slot a = p2 and a/ on p1, slot b = p3 and b/ on p1, the slot
//! state at LBA 0x800 (state.rs). The trusted keys: /etc/c3-update/keys/*.pub
//! (minisign).

mod install;
mod manifest;
mod state;

use state::{Slot, State};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

const CONFIRM_TIMEOUT: Duration = Duration::from_secs(300);

/// A buffer with 4 KiB alignment, for O_DIRECT.
pub struct Aligned {
    ptr: *mut u8,
    layout: std::alloc::Layout,
}

impl Aligned {
    pub fn new(len: usize) -> Aligned {
        let layout = std::alloc::Layout::from_size_align(len, 4096).unwrap();
        let ptr = unsafe { std::alloc::alloc_zeroed(layout) };
        assert!(!ptr.is_null());
        Aligned { ptr, layout }
    }

    pub fn as_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.layout.size()) }
    }

    pub fn as_ref(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.layout.size()) }
    }
}

impl Drop for Aligned {
    fn drop(&mut self) {
        unsafe { std::alloc::dealloc(self.ptr, self.layout) }
    }
}

fn running() -> Result<Slot, String> {
    let cmdline = fs::read_to_string("/proc/cmdline").map_err(|e| e.to_string())?;
    state::running_slot(&cmdline).ok_or_else(|| "no c3.slot= on the kernel command line (a card without slots)".into())
}

fn slot_version(s: Slot) -> String {
    fs::read_to_string(Path::new(install::BOOT).join(s.name()).join("version"))
        .map(|v| v.trim().to_string())
        .unwrap_or_else(|_| "no system".into())
}

fn status() -> Result<(), String> {
    let run = running()?;
    let st = State::read()?;
    println!("running: slot {} ({})", run.name(), fs::read_to_string("/etc/c3-release").unwrap_or_default().trim());
    println!("state:   {}", st);
    for s in [Slot::A, Slot::B] {
        println!("slot {}:  {} ({})", s.name(), slot_version(s), s.partition());
    }
    let keys = install::trusted_keys(install::KEYS);
    println!("keys:    {}", if keys.is_empty() { "none".to_string() } else { keys.iter().map(|k| k.0.as_str()).collect::<Vec<_>>().join(", ") });
    Ok(())
}

fn reboot() -> ! {
    let _ = std::process::Command::new("/sbin/reboot").status();
    std::process::exit(0)
}

/// c3hwd answers on its socket.
fn c3hwd_ok() -> bool {
    let Ok(mut s) = UnixStream::connect("/run/c3hwd.sock") else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    if s.write_all(b"{\"cmd\":\"state\"}\n").is_err() {
        return false;
    }
    let mut line = String::new();
    BufReader::new(s).read_line(&mut line).is_ok() && line.contains("\"state\"")
}

/// Node-RED answers on port 1880.
fn node_red_ok() -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&"127.0.0.1:1880".parse().unwrap(), Duration::from_secs(5)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    if s.write_all(b"GET / HTTP/1.0\r\nHost: localhost\r\n\r\n").is_err() {
        return false;
    }
    let mut head = [0u8; 16];
    let n = s.read(&mut head).unwrap_or(0);
    let h = String::from_utf8_lossy(&head[..n]);
    // "HTTP/1.1 200 ..."
    h.starts_with("HTTP/1.") && h.get(8..).is_some_and(|r| r.trim_start().starts_with('2'))
}

/// The checks of the services that start in the default runlevel.
fn healthy() -> Result<(), String> {
    let enabled = |s: &str| Path::new("/etc/runlevels/default").join(s).exists();
    if enabled("c3hwd") && !c3hwd_ok() {
        return Err("c3hwd does not answer".into());
    }
    if enabled("node-red") && !node_red_ok() {
        return Err("Node-RED does not answer".into());
    }
    Ok(())
}

fn make_good(run: Slot, mut st: State) -> Result<(), String> {
    st.good = run;
    st.try_slot = None;
    st.tries = 0;
    st.write()?;
    println!("slot {} ({}) is the good slot", run.name(), slot_version(run));
    Ok(())
}

fn confirm() -> Result<(), String> {
    let run = running()?;
    let st = State::read()?;
    if st.try_slot != Some(run) {
        if st.good != run {
            eprintln!("c3-update: slot {} runs, but the good slot is {} (c3.txt?)", run.name(), st.good.name());
        }
        println!("{}: nothing to confirm", st);
        return Ok(());
    }
    println!("slot {} on try ({} of 3 starts): waiting until the unit is healthy", run.name(), st.tries);
    let t0 = Instant::now();
    let mut last = String::new();
    while t0.elapsed() < CONFIRM_TIMEOUT {
        match healthy() {
            Ok(()) => return make_good(run, State::read()?),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_secs(5));
    }
    eprintln!("c3-update: slot {} is not healthy after {} s ({}): reboot", run.name(), CONFIRM_TIMEOUT.as_secs(), last);
    reboot()
}

fn usage() -> ! {
    eprintln!("usage: c3-update status | install [--reboot] <bundle|-> | confirm | mark-good | verify [--keys <dir>] <bundle|->");
    std::process::exit(2)
}

fn main() {
    // Exit quietly when the reader of stdout goes away ("c3-update status | head").
    unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    let a: Vec<String> = std::env::args().collect();
    let r = match a.get(1).map(String::as_str) {
        Some("status") => status(),
        Some("confirm") => confirm(),
        Some("verify") => {
            let (keys, path) = match a.get(2).map(String::as_str) {
                Some("--keys") => (a.get(3).cloned().unwrap_or_else(|| usage()), a.get(4)),
                _ => (install::KEYS.to_string(), a.get(2)),
            };
            let Some(path) = path else { usage() };
            let src: Result<Box<dyn Read>, String> = if path == "-" {
                Ok(Box::new(std::io::stdin().lock()))
            } else {
                fs::File::open(path).map(|f| Box::new(f) as Box<dyn Read>).map_err(|e| format!("{}: {}", path, e))
            };
            src.and_then(|s| install::verify(std::io::BufReader::with_capacity(1 << 20, s), &keys)).map(|m| println!("{}", m))
        }
        Some("mark-good") => running().and_then(|run| {
            let st = State::read()?;
            if st.good == run && st.try_slot.is_none() {
                println!("slot {} is the good slot", run.name());
                Ok(())
            } else {
                make_good(run, st)
            }
        }),
        Some("install") => {
            let (do_reboot, path) = match a.get(2).map(String::as_str) {
                Some("--reboot") => (true, a.get(3)),
                _ => (false, a.get(2)),
            };
            let Some(path) = path else { usage() };
            running().and_then(|run| {
                let src: Box<dyn Read> = if path == "-" {
                    Box::new(std::io::stdin().lock())
                } else {
                    Box::new(fs::File::open(path).map_err(|e| format!("{}: {}", path, e))?)
                };
                let (slot, version) = install::install(std::io::BufReader::with_capacity(1 << 20, src), run)?;
                println!("slot {} has {}. It starts at the next reboot, on try.", slot.name(), version);
                if do_reboot {
                    reboot();
                }
                Ok(())
            })
        }
        _ => usage(),
    };
    if let Err(e) = r {
        eprintln!("c3-update: {}", e);
        std::process::exit(1);
    }
}
