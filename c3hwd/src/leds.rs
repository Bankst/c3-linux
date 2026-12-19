// SPDX-License-Identifier: GPL-2.0-or-later
//! The status LEDs through the Linux LED class (gpio-leds in the device
//! tree: "pwr", "net", "msg", "status"). A missing LED is ignored. The
//! start LED blinks while the unit starts. It is the front PWR LED when
//! the board has one that Linux controls (DMPS3). On the CP3N the front
//! PWR LED shows the supply only, so the start LED is "status", a LED on
//! the board inside the case. The PWR LED of the DMPS3 has only one color
//! for Linux: the amber of the stock firmware comes from the board line
//! PROC_INIT_DONE (GPIO3_31), which also holds the Ethernet parts, so
//! c3hwd shows "starting" with a blink.

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::Duration;

fn w(led: &str, file: &str, v: &str) {
    let _ = fs::write(format!("/sys/class/leds/{}/{}", led, file), v);
}

pub fn on(led: &str) {
    w(led, "trigger", "none");
    w(led, "brightness", "1");
}

pub fn off(led: &str) {
    w(led, "trigger", "none");
    w(led, "brightness", "0");
}

pub fn blink(led: &str, on_ms: u32, off_ms: u32) {
    w(led, "trigger", "timer");
    w(led, "delay_on", &on_ms.to_string());
    w(led, "delay_off", &off_ms.to_string());
}

/// One-shot mode: each shot() lights the LED for on_ms.
pub fn oneshot(led: &str, on_ms: u32) {
    w(led, "trigger", "oneshot");
    w(led, "delay_on", &on_ms.to_string());
    w(led, "delay_off", "10");
}

pub fn shot(led: &str) {
    w(led, "shot", "1");
}

/// Node-RED answers on port 1880 with a 2xx status.
fn node_red_answers() -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&"127.0.0.1:1880".parse().unwrap(), Duration::from_secs(3)) else { return false };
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

/// The start LED: "pwr" when the device tree has it, else "status".
pub fn start_led() -> &'static str {
    if Path::new("/sys/class/leds/pwr").exists() {
        "pwr"
    } else {
        "status"
    }
}

/// The start LED blinks (half period ms) until the program runs, then
/// stays on. The program is Node-RED when it starts in the default
/// runlevel. The device tree starts the blink at the start of the kernel,
/// so the blink shows the whole start of the unit.
pub fn start_until_ready(ms: u32) {
    let led = start_led();
    blink(led, ms, ms);
    if Path::new("/etc/runlevels/default/node-red").exists() {
        while !node_red_answers() {
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    on(led);
}
