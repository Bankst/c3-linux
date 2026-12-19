// SPDX-License-Identifier: GPL-2.0-or-later
//! USB HID devices on the rear USB ports (keyboards, barcode scanners,
//! presenters, keypads). A scan thread finds new input devices with "usb"
//! in their sysfs path. One reader thread per device reports key events and,
//! for keyboards, the typed line (US layout) when Enter is pressed.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const EV_KEY: u16 = 1;
const KEY_ENTER: u16 = 28;
const KEY_KPENTER: u16 = 96;
const KEY_BACKSPACE: u16 = 14;
const KEY_LEFTSHIFT: u16 = 42;
const KEY_RIGHTSHIFT: u16 = 54;
/// Longest typed line that is kept (a scanner without Enter does not grow it forever).
const LINE_MAX: usize = 512;

/// Linux key code -> (character, shifted character), US layout.
fn key_char(code: u16, shift: bool) -> Option<char> {
    const ROW1: &[u8] = b"1234567890-=";
    const ROW1S: &[u8] = b"!@#$%^&*()_+";
    const ROW2: &[u8] = b"qwertyuiop[]";
    const ROW3: &[u8] = b"asdfghjkl;'`";
    const ROW4: &[u8] = b"\\zxcvbnm,./";
    const ROW4S: &[u8] = b"|ZXCVBNM<>?";
    let c = match code {
        2..=13 => (if shift { ROW1S } else { ROW1 })[(code - 2) as usize],
        16..=27 => ROW2[(code - 16) as usize],
        30..=41 => ROW3[(code - 30) as usize],
        43..=53 => (if shift { ROW4S } else { ROW4 })[(code - 43) as usize],
        57 => b' ',
        15 => b'\t',
        71..=73 => b"789"[(code - 71) as usize],
        75..=77 => b"456"[(code - 75) as usize],
        79..=81 => b"123"[(code - 79) as usize],
        82 => b'0',
        83 => b'.',
        55 => b'*',
        74 => b'-',
        78 => b'+',
        98 => b'/',
        _ => return None,
    } as char;
    if !shift {
        return Some(c);
    }
    Some(match (code, c) {
        (16..=27, '[') => '{',
        (16..=27, ']') => '}',
        (30..=41, ';') => ':',
        (30..=41, '\'') => '"',
        (30..=41, '`') => '~',
        (_, c) if c.is_ascii_lowercase() => c.to_ascii_uppercase(),
        (_, c) => c,
    })
}

/// The input devices on USB: (event node, device name, sysfs path).
fn find() -> Vec<(String, String, String)> {
    let mut v = Vec::new();
    let Ok(dir) = fs::read_dir("/sys/class/input") else { return v };
    for e in dir.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if !n.starts_with("event") {
            continue;
        }
        let path = fs::canonicalize(e.path()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        if !path.contains("/usb") {
            continue;
        }
        let name = fs::read_to_string(e.path().join("device/name")).unwrap_or_default().trim().to_string();
        v.push((n, name, path));
    }
    v
}

/// The USB port path of a sysfs path, for example "1-1.3" (hub port 3).
fn usb_port(path: &str) -> String {
    path.split('/')
        .filter(|s| s.contains('-') && !s.contains(':') && s.chars().next().is_some_and(|c| c.is_ascii_digit()))
        .last()
        .unwrap_or("")
        .to_string()
}

fn reader(node: String, name: String, port: String, publish: Arc<dyn Fn(Value) + Send + Sync>, open: Arc<Mutex<HashSet<String>>>) {
    thread::spawn(move || {
        if let Ok(mut f) = fs::File::open(format!("/dev/input/{}", node)) {
            publish(json!({"ev": "hid", "device": name, "port": port, "state": "attached"}));
            let mut ev = [0u8; 16];
            let mut shift = false;
            let mut line = String::new();
            while f.read_exact(&mut ev).is_ok() {
                // struct input_event on 32-bit ARM: 2 x u32 time, u16 type, u16 code, s32 value.
                let typ = u16::from_ne_bytes([ev[8], ev[9]]);
                let code = u16::from_ne_bytes([ev[10], ev[11]]);
                let value = i32::from_ne_bytes([ev[12], ev[13], ev[14], ev[15]]);
                if typ != EV_KEY {
                    continue;
                }
                if code == KEY_LEFTSHIFT || code == KEY_RIGHTSHIFT {
                    shift = value != 0;
                }
                // value: 0 release, 1 press, 2 auto-repeat.
                publish(json!({"ev": "hid", "device": name, "port": port, "code": code, "value": value}));
                if value == 0 {
                    continue;
                }
                match code {
                    KEY_ENTER | KEY_KPENTER => {
                        publish(json!({"ev": "hid", "device": name, "port": port, "line": std::mem::take(&mut line)}));
                    }
                    KEY_BACKSPACE => {
                        line.pop();
                    }
                    _ => {
                        if let Some(c) = key_char(code, shift) {
                            if line.len() < LINE_MAX {
                                line.push(c);
                            }
                        }
                    }
                }
            }
            publish(json!({"ev": "hid", "device": name, "port": port, "state": "detached"}));
        }
        open.lock().unwrap().remove(&node);
    });
}

/// Watches for USB input devices and reports their events. Runs forever.
pub fn run(publish: impl Fn(Value) + Send + Sync + 'static) {
    let publish: Arc<dyn Fn(Value) + Send + Sync> = Arc::new(publish);
    let open = Arc::new(Mutex::new(HashSet::new()));
    loop {
        for (node, name, path) in find() {
            if open.lock().unwrap().insert(node.clone()) {
                reader(node, name, usb_port(&path), Arc::clone(&publish), Arc::clone(&open));
            }
        }
        thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        assert_eq!(key_char(30, false), Some('a'));
        assert_eq!(key_char(30, true), Some('A'));
        assert_eq!(key_char(2, true), Some('!'));
        assert_eq!(key_char(11, false), Some('0'));
        assert_eq!(key_char(26, true), Some('{'));
        assert_eq!(key_char(53, true), Some('?'));
        assert_eq!(key_char(KEY_ENTER, false), None);
    }

    #[test]
    fn port() {
        assert_eq!(usb_port("/sys/devices/soc0/soc/5000/53f80200.usb/ci_hdrc.1/usb1/1-1/1-1.3/1-1.3:1.0/0003:046D:C31C.0001/input/input3/event3"), "1-1.3");
    }
}
