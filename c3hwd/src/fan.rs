// SPDX-License-Identifier: GPL-2.0-or-later
//! Fan control on the hottest temperature sensor (hwmon: LM63 local and
//! remote, the LM77s). c3hwd owns the fan: clients get the temperatures,
//! the speed and the faults, but cannot set the fan. The LM63 PWM runs in
//! manual mode. The LM63 lookup table (programmed at boot by the dmps3-fan
//! service) is the fallback when c3hwd stops.
//!
//! Curve: 30 % up to 40 degC, 60 % at 50 degC, 100 % from 55 degC. Below
//! about 18 % the fans stall (tach test 2026-12-13), so 30 % is the floor.
//! The speed goes up at once and down by 5 % per cycle, and only when the
//! temperature is 2 degC below the point that set it.

use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

pub const HOT_C: f64 = 65.0;
pub const MIN_PCT: f64 = 30.0;
const CYCLE: Duration = Duration::from_secs(2);

#[derive(Clone, Serialize, PartialEq)]
pub struct FanStatus {
    /// The speed c3hwd drives, in percent (0 on a board with no fan).
    pub speed: u8,
    pub temps: BTreeMap<String, f64>,
    pub max: f64,
    pub fault: Option<String>,
}

pub fn curve(t: f64) -> f64 {
    if t <= 40.0 {
        MIN_PCT
    } else if t <= 50.0 {
        MIN_PCT + (t - 40.0) * 3.0
    } else if t <= 55.0 {
        60.0 + (t - 50.0) * 8.0
    } else {
        100.0
    }
}

struct Sensors {
    lm63: Option<PathBuf>,
    /// (key, temperature file) of the other chips, key = name_address.
    others: Vec<(String, PathBuf)>,
}

fn find() -> Sensors {
    let mut s = Sensors { lm63: None, others: Vec::new() };
    let Ok(rd) = fs::read_dir("/sys/class/hwmon") else { return s };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    dirs.sort();
    for d in dirs {
        let name = fs::read_to_string(d.join("name")).unwrap_or_default().trim().to_string();
        if name == "lm63" {
            s.lm63 = Some(d);
            continue;
        }
        let addr = fs::canonicalize(d.join("device"))
            .ok()
            .and_then(|p| p.file_name().map(|f| f.to_string_lossy().to_string()))
            .and_then(|f| f.split('-').nth(1).map(|a| a.trim_start_matches("00").to_string()))
            .unwrap_or_default();
        let t = d.join("temp1_input");
        if t.exists() {
            let key = if addr.is_empty() { name } else { format!("{}_{}", name, addr) };
            s.others.push((key, t));
        }
    }
    s
}

fn read_c(p: &Path) -> Option<f64> {
    fs::read_to_string(p).ok()?.trim().parse::<f64>().ok().map(|v| v / 1000.0)
}

fn write(p: &Path, v: &str) -> bool {
    fs::write(p, v).is_ok()
}

/// Runs the control loop forever. report() gets the status after each
/// cycle. `expect_lm63`: the board has the LM63 (DMPS3), so a missing one
/// is a sensor fault. On other boards the loop only reports the
/// temperatures.
pub fn run(expect_lm63: bool, report: impl Fn(FanStatus)) {
    let s = find();
    let mut applied = 100.0f64;
    let mut fails = 0u32;
    let mut last_report = Instant::now() - Duration::from_secs(60);
    let mut last: Option<FanStatus> = None;
    loop {
        let mut temps = BTreeMap::new();
        let mut ok = true;
        match &s.lm63 {
            Some(d) => match (read_c(&d.join("temp1_input")), read_c(&d.join("temp2_input"))) {
                (Some(a), Some(b)) => {
                    temps.insert("board".to_string(), a);
                    temps.insert("remote".to_string(), b);
                }
                _ => ok = false,
            },
            None => ok = !expect_lm63,
        }
        for (k, p) in &s.others {
            match read_c(p) {
                Some(v) => {
                    temps.insert(k.clone(), v);
                }
                None => ok = false,
            }
        }
        fails = if ok { 0 } else { fails + 1 };
        let max = temps.values().cloned().fold(f64::MIN, f64::max);
        let fault = if fails >= 3 {
            Some("temperature sensor read failed".to_string())
        } else if max >= HOT_C {
            Some(format!("over temperature ({:.1} degC)", max))
        } else {
            None
        };

        let mut speed = 0.0;
        if let Some(d) = &s.lm63 {
            let target = if fails >= 3 {
                100.0
            } else {
                let up = curve(max);
                if up >= applied {
                    up
                } else {
                    let down = curve(max + 2.0);
                    if down < applied {
                        (applied - 5.0).max(down)
                    } else {
                        applied
                    }
                }
            };
            if fs::read_to_string(d.join("pwm1_enable")).map(|v| v.trim() != "1").unwrap_or(true) {
                write(&d.join("pwm1_enable"), "1");
            }
            write(&d.join("pwm1"), &((target * 255.0 / 100.0).round() as u32).to_string());
            applied = target;
            speed = target;
        }

        let st = FanStatus {
            speed: speed.round() as u8,
            temps: temps.iter().map(|(k, v)| (k.clone(), (v * 10.0).round() / 10.0)).collect(),
            max: (max * 10.0).round() / 10.0,
            fault,
        };
        if last.as_ref() != Some(&st) || last_report.elapsed() >= Duration::from_secs(10) {
            report(st.clone());
            last = Some(st);
            last_report = Instant::now();
        }
        thread::sleep(CYCLE);
    }
}
