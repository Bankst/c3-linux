// SPDX-License-Identifier: GPL-2.0-or-later
//! The SW-R button (gpio-keys in the device tree, KEY_RESTART). Stock
//! restarts the control program. Here the program is Node-RED.

use std::fs;
use std::io::Read;
use std::thread;
use std::time::Duration;

const EV_KEY: u16 = 1;
const KEY_RESTART: u16 = 0x198;

/// The event device of the gpio-keys driver.
fn find() -> Option<String> {
    for e in fs::read_dir("/sys/class/input").ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") {
            continue;
        }
        let name = fs::read_to_string(e.path().join("device/name")).unwrap_or_default();
        if name.trim() == "gpio-keys" {
            return Some(format!("/dev/input/{}", n));
        }
    }
    None
}

/// Calls on_press for each SW-R press. Runs forever.
pub fn run(on_press: impl Fn()) {
    loop {
        let Some(dev) = find() else {
            thread::sleep(Duration::from_secs(10));
            continue;
        };
        let Ok(mut f) = fs::File::open(&dev) else {
            thread::sleep(Duration::from_secs(10));
            continue;
        };
        // struct input_event on 32-bit ARM: 2 x u32 time, u16 type, u16 code, s32 value.
        let mut ev = [0u8; 16];
        while f.read_exact(&mut ev).is_ok() {
            let typ = u16::from_ne_bytes([ev[8], ev[9]]);
            let code = u16::from_ne_bytes([ev[10], ev[11]]);
            let value = i32::from_ne_bytes([ev[12], ev[13], ev[14], ev[15]]);
            if typ == EV_KEY && code == KEY_RESTART && value == 1 {
                on_press();
            }
        }
        thread::sleep(Duration::from_secs(1));
    }
}
