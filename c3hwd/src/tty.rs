// SPDX-License-Identifier: GPL-2.0-or-later
//! COM ports on Linux serial devices: the Exar USB UARTs of the CP3N (and
//! other 3-Series units) on the internal USB hub. The stock OS numbers them:
//! COM 1 = XR21V1410 (04e2:1410), COM 2 and COM 3 = the two channels of the
//! XR21V1412 (04e2:1412, interfaces 0 and 2). The same JSON requests as the
//! DMPS3 COM port (com_config, com_send, com_rts) with "port": 1-3.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::io::AsRawFd;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

/// (USB product id, interface number) for COM 1, 2, 3.
const PORTS: [(&str, &str); 3] = [("1410", "00"), ("1412", "00"), ("1412", "02")];

/// The tty name of COM n (1-3), found through sysfs.
pub fn find(n: usize) -> Option<String> {
    let (pid, ifnum) = PORTS.get(n.checked_sub(1)?)?;
    for e in fs::read_dir("/sys/class/tty").ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("ttyUSB") {
            continue;
        }
        // .../1-1.4/1-1.4:1.2/ttyUSB2/tty/ttyUSB2
        let Ok(dev) = fs::canonicalize(e.path().join("device")) else { continue };
        let Some(intf) = dev.parent() else { continue };
        let Some(usb) = intf.parent() else { continue };
        let rd = |p: &std::path::Path, f: &str| fs::read_to_string(p.join(f)).unwrap_or_default().trim().to_string();
        if rd(usb, "idVendor") == "04e2" && rd(usb, "idProduct") == *pid && rd(intf, "bInterfaceNumber") == *ifnum {
            return Some(name);
        }
    }
    None
}

/// The COM ports that this unit has on Linux serial devices.
pub fn available() -> Vec<usize> {
    (1..=PORTS.len()).filter(|&n| find(n).is_some()).collect()
}

fn baud(b: u64) -> Result<libc::speed_t, String> {
    Ok(match b {
        300 => libc::B300,
        600 => libc::B600,
        1200 => libc::B1200,
        1800 => libc::B1800,
        2400 => libc::B2400,
        4800 => libc::B4800,
        9600 => libc::B9600,
        19200 => libc::B19200,
        38400 => libc::B38400,
        57600 => libc::B57600,
        115200 => libc::B115200,
        230400 => libc::B230400,
        _ => return Err(format!("baud {}: 300-230400 (standard rates)", b)),
    })
}

struct Port {
    file: fs::File,
}

type Open = Arc<Mutex<HashMap<usize, Arc<Port>>>>;

pub type Publish = Arc<dyn Fn(Value) + Send + Sync>;

#[derive(Default)]
pub struct Ports {
    open: Open,
    publish: Mutex<Option<Publish>>,
}

impl Ports {
    /// Opens (or reconfigures) COM n with the settings of a com_config request.
    /// Sets the function that publishes the receive events (once, at start).
    pub fn set_publisher(&self, p: Publish) {
        *self.publish.lock().unwrap() = Some(p);
    }

    pub fn config(&self, n: usize, req: &Value) -> Result<Value, String> {
        let publish = self.publish.lock().unwrap().clone().ok_or("no publisher")?;
        let name = find(n).ok_or_else(|| format!("COM {} not found", n))?;
        let port = {
            let mut open = self.open.lock().unwrap();
            match open.get(&n) {
                Some(p) => Arc::clone(p),
                None => {
                    let file = fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .custom_flags_noctty()
                        .open(format!("/dev/{}", name))
                        .map_err(|e| format!("/dev/{}: {}", name, e))?;
                    let p = Arc::new(Port { file });
                    open.insert(n, Arc::clone(&p));
                    reader(n, Arc::clone(&p), publish, Arc::clone(&self.open));
                    p
                }
            }
        };
        set_termios(port.file.as_raw_fd(), req)?;
        Ok(json!({"port": n, "tty": name}))
    }

    fn get(&self, n: usize) -> Result<Arc<Port>, String> {
        self.open.lock().unwrap().get(&n).cloned().ok_or_else(|| format!("COM {} is not configured (com_config first)", n))
    }

    pub fn send(&self, n: usize, data: &[u8]) -> Result<(), String> {
        let p = self.get(n)?;
        (&p.file).write_all(data).map_err(|e| e.to_string())
    }

    pub fn rts(&self, n: usize, on: bool) -> Result<(), String> {
        let p = self.get(n)?;
        let bit: libc::c_int = libc::TIOCM_RTS;
        let req = if on { libc::TIOCMBIS } else { libc::TIOCMBIC };
        if unsafe { libc::ioctl(p.file.as_raw_fd(), req, &bit) } < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }
}

trait NoCtty {
    fn custom_flags_noctty(&mut self) -> &mut Self;
}

impl NoCtty for fs::OpenOptions {
    fn custom_flags_noctty(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NOCTTY)
    }
}

fn set_termios(fd: libc::c_int, req: &Value) -> Result<(), String> {
    let mut t: libc::termios = unsafe { std::mem::zeroed() };
    if unsafe { libc::tcgetattr(fd, &mut t) } < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    unsafe { libc::cfmakeraw(&mut t) };
    let sp = baud(req["baud"].as_u64().unwrap_or(9600))?;
    unsafe {
        libc::cfsetispeed(&mut t, sp);
        libc::cfsetospeed(&mut t, sp);
    }
    t.c_cflag |= libc::CLOCAL | libc::CREAD;
    t.c_cflag &= !(libc::PARENB | libc::PARODD | libc::CSIZE | libc::CSTOPB | libc::CRTSCTS);
    match req["parity"].as_str().unwrap_or("none") {
        "none" => {}
        "even" => t.c_cflag |= libc::PARENB,
        "odd" => t.c_cflag |= libc::PARENB | libc::PARODD,
        p => return Err(format!("parity {:?}: none, even or odd", p)),
    }
    t.c_cflag |= match req["data_bits"].as_u64().unwrap_or(8) {
        8 => libc::CS8,
        7 => libc::CS7,
        d => return Err(format!("data_bits {}: 7 or 8", d)),
    };
    match req["stop_bits"].as_u64().unwrap_or(1) {
        1 => {}
        2 => t.c_cflag |= libc::CSTOPB,
        s => return Err(format!("stop_bits {}: 1 or 2", s)),
    }
    t.c_iflag &= !(libc::IXON | libc::IXOFF | libc::IXANY);
    match req["handshake"].as_str().unwrap_or("none") {
        "none" => {}
        "rtscts" => t.c_cflag |= libc::CRTSCTS,
        "xonxoff" => t.c_iflag |= libc::IXON | libc::IXOFF,
        h => return Err(format!("handshake {:?}: none, rtscts or xonxoff on this port", h)),
    }
    // Reads return after 0.1 s of quiet line or 255 bytes.
    t.c_cc[libc::VMIN] = 0;
    t.c_cc[libc::VTIME] = 1;
    if unsafe { libc::tcsetattr(fd, libc::TCSANOW, &t) } < 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

fn reader(n: usize, p: Arc<Port>, publish: Arc<dyn Fn(Value) + Send + Sync>, open: Open) {
    thread::spawn(move || {
        let mut buf = [0u8; 512];
        loop {
            match (&p.file).read(&mut buf) {
                Ok(0) => continue,
                Ok(k) => {
                    let d = &buf[..k];
                    publish(json!({"ev": "com_rx", "port": n,
                                   "text": String::from_utf8_lossy(d), "hex": crate::state::hex(d)}));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    publish(json!({"ev": "com_error", "port": n, "error": e.to_string()}));
                    // The UART left the bus: forget the port, so com_config opens it again.
                    open.lock().unwrap().remove(&n);
                    thread::sleep(Duration::from_secs(1));
                    return;
                }
            }
        }
    });
}
