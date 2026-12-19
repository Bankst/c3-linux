// SPDX-License-Identifier: GPL-2.0-or-later
//! The USB devices of the board, from sysfs. A model that the image does
//! not know can have more controllers than its family. c3hwd logs each
//! device that it does not use and that has no kernel driver, and each
//! Crestron device (USB vendor 14be) that it does not know. These
//! devices are the start of the work on a new model.
//!
//!   {"cmd":"usb"}   every device on the bus and who uses it

use crate::link;
use serde_json::{json, Value};
use std::fs;
use std::path::Path;

const DEVICES: &str = "/sys/bus/usb/devices";
const CRESTRON: u16 = link::VID;

#[derive(Clone, Debug, Default)]
pub struct Intf {
    pub num: u8,
    pub class: u8,
    pub subclass: u8,
    pub protocol: u8,
    pub driver: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Dev {
    /// The sysfs name, for example "1-1.3" (the port path)
    pub name: String,
    pub vid: u16,
    pub pid: u16,
    pub class: u8,
    pub manufacturer: String,
    pub product: String,
    pub interfaces: Vec<Intf>,
}

impl Dev {
    pub fn key(&self) -> String {
        format!("{} {:04x}:{:04x}", self.name, self.vid, self.pid)
    }

    fn hub(&self) -> bool {
        self.class == 9
    }

    /// c3hwd drives this device itself (the MCUs, the I/O processor) or
    /// through its tty (the Exar UARTs of the COM ports).
    pub fn used_by_c3hwd(&self) -> bool {
        (self.vid == CRESTRON && [link::PID_APP, link::PID_BTL, link::PID_IOP].contains(&self.pid)) || self.vid == 0x04e2
    }

    /// Who uses the device: "c3hwd", "hub", the kernel drivers, or "none".
    pub fn user(&self) -> String {
        if self.used_by_c3hwd() {
            return "c3hwd".into();
        }
        if self.hub() {
            return "hub".into();
        }
        let mut d: Vec<&str> = self.interfaces.iter().filter_map(|i| i.driver.as_deref()).collect();
        d.sort();
        d.dedup();
        if d.is_empty() {
            "none".into()
        } else {
            d.join(",")
        }
    }

    /// A device to log: a Crestron device that c3hwd does not know, or a
    /// device with no user.
    pub fn is_new(&self) -> bool {
        !self.used_by_c3hwd() && !self.hub() && (self.vid == CRESTRON || self.user() == "none")
    }

    pub fn describe(&self) -> String {
        let intf: Vec<String> = self
            .interfaces
            .iter()
            .map(|i| {
                format!(
                    "{}:{:02x}/{:02x}/{:02x}{}",
                    i.num,
                    i.class,
                    i.subclass,
                    i.protocol,
                    i.driver.as_ref().map(|d| format!(" {}", d)).unwrap_or_default()
                )
            })
            .collect();
        format!(
            "{} {:04x}:{:04x} {:?} {:?} class {:02x}, interfaces [{}]",
            self.name,
            self.vid,
            self.pid,
            self.manufacturer,
            self.product,
            self.class,
            intf.join(", ")
        )
    }

    pub fn to_json(&self) -> Value {
        json!({
            "port": self.name, "vid": format!("{:04x}", self.vid), "pid": format!("{:04x}", self.pid),
            "manufacturer": self.manufacturer, "product": self.product, "class": self.class,
            "user": self.user(), "new": self.is_new(),
            "interfaces": self.interfaces.iter().map(|i| json!({
                "num": i.num, "class": i.class, "subclass": i.subclass, "protocol": i.protocol, "driver": i.driver,
            })).collect::<Vec<_>>(),
        })
    }
}

fn rd(p: &Path, f: &str) -> String {
    fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string()
}

fn hex(p: &Path, f: &str) -> u16 {
    u16::from_str_radix(&rd(p, f), 16).unwrap_or(0)
}

/// The devices under root (normally /sys/bus/usb/devices), with the root
/// hubs.
pub fn scan_dir(root: &str) -> Vec<Dev> {
    let Ok(dir) = fs::read_dir(root) else { return Vec::new() };
    let mut names: Vec<String> = dir.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    names.sort();
    let mut v = Vec::new();
    for name in names.iter().filter(|n| !n.contains(':')) {
        let p = Path::new(root).join(name);
        if !p.join("idVendor").exists() {
            continue;
        }
        let prefix = format!("{}:", name);
        let interfaces = names
            .iter()
            .filter(|n| n.starts_with(&prefix))
            .map(|n| {
                let ip = Path::new(root).join(n);
                Intf {
                    num: hex(&ip, "bInterfaceNumber") as u8,
                    class: hex(&ip, "bInterfaceClass") as u8,
                    subclass: hex(&ip, "bInterfaceSubClass") as u8,
                    protocol: hex(&ip, "bInterfaceProtocol") as u8,
                    driver: fs::read_link(ip.join("driver"))
                        .ok()
                        .and_then(|l| l.file_name().map(|f| f.to_string_lossy().to_string())),
                }
            })
            .collect();
        v.push(Dev {
            name: name.clone(),
            vid: hex(&p, "idVendor"),
            pid: hex(&p, "idProduct"),
            class: hex(&p, "bDeviceClass") as u8,
            manufacturer: rd(&p, "manufacturer"),
            product: rd(&p, "product"),
            interfaces,
        });
    }
    v
}

pub fn scan() -> Vec<Dev> {
    scan_dir(DEVICES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(vid: u16, pid: u16, class: u8, drivers: &[Option<&str>]) -> Dev {
        Dev {
            name: "1-1.2".into(),
            vid,
            pid,
            class,
            interfaces: drivers
                .iter()
                .enumerate()
                .map(|(n, d)| Intf { num: n as u8, driver: d.map(str::to_string), ..Default::default() })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn known_devices_are_not_new() {
        assert!(!dev(0x14be, link::PID_APP, 0xff, &[None]).is_new());
        assert!(!dev(0x14be, link::PID_IOP, 0, &[None]).is_new());
        assert!(!dev(0x04e2, 0x1412, 0, &[Some("xr_serial")]).is_new());
        assert!(!dev(0x0424, 0x2514, 9, &[Some("hub")]).is_new());
        assert!(!dev(0x046d, 0xc31c, 0, &[Some("usbhid"), Some("usbhid")]).is_new());
    }

    #[test]
    fn new_devices() {
        // A Crestron controller that c3hwd does not know, with a driver or not
        assert!(dev(0x14be, 0x0021, 0xff, &[None]).is_new());
        assert!(dev(0x14be, 0x0022, 0, &[Some("usbhid")]).is_new());
        // A device with no driver
        assert!(dev(0x1234, 0x5678, 0, &[None, None]).is_new());
        assert_eq!(dev(0x1234, 0x5678, 0, &[None]).user(), "none");
    }

    #[test]
    fn scan_of_a_sysfs_tree() {
        let root = std::env::temp_dir().join(format!("c3hwd-usb-{}", std::process::id()));
        let w = |p: &str, f: &str, v: &str| {
            fs::create_dir_all(root.join(p)).unwrap();
            fs::write(root.join(p).join(f), v).unwrap();
        };
        w("1-1.3", "idVendor", "14be\n");
        w("1-1.3", "idProduct", "0021\n");
        w("1-1.3", "bDeviceClass", "00\n");
        w("1-1.3", "product", "X\n");
        w("1-1.3:1.0", "bInterfaceNumber", "00\n");
        w("1-1.3:1.0", "bInterfaceClass", "ff\n");
        let v = scan_dir(root.to_str().unwrap());
        fs::remove_dir_all(&root).unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].vid, v[0].pid, v[0].interfaces.len()), (0x14be, 0x0021, 1));
        assert_eq!(v[0].interfaces[0].class, 0xff);
        assert!(v[0].is_new());
    }
}
