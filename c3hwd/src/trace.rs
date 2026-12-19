// SPDX-License-Identifier: GPL-2.0-or-later
//! Timing: the monotonic clock in microseconds (the clock of
//! process.hrtime in Node.js, so clients can compare it with the "ts" of
//! the events) and an optional trace log of the packets and requests.
//! {"cmd":"trace","on":true} turns the log on. It goes to stderr (the
//! c3hwd log) as "T <us> <text>".

use std::sync::atomic::{AtomicBool, Ordering};

static ON: AtomicBool = AtomicBool::new(false);

pub fn now_us() -> u64 {
    let mut t: libc::timespec = unsafe { std::mem::zeroed() };
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as u64 * 1_000_000 + t.tv_nsec as u64 / 1000
}

pub fn set(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub fn log(text: std::fmt::Arguments) {
    if on() {
        eprintln!("T {} {}", now_us(), text);
    }
}

#[macro_export]
macro_rules! trace {
    ($($a:tt)*) => {
        if $crate::trace::on() {
            $crate::trace::log(format_args!($($a)*));
        }
    };
}
