// SPDX-License-Identifier: GPL-2.0-or-later
//! Settings that survive a restart (JSON file).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

const PATH: &str = "/var/lib/c3hwd/settings.json";

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The automatic source selection, restored at start (stock default: on).
    pub auto_mode: bool,
    /// Master volume (0.1 dB) set at start, per output ("analog", "digital").
    /// An output that is not in the map gets its last volume (audio).
    pub startup_volume: BTreeMap<String, i32>,
    /// Audio presets: "<output>.<1-5>" -> signal name -> value.
    pub presets: BTreeMap<String, BTreeMap<String, Value>>,
    /// DMPS3: the last volumes, program levels and mutes of the outputs, as
    /// wire values (audio.rs). c3hwd writes them after the IN MCU starts.
    pub audio: BTreeMap<String, i32>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            auto_mode: true,
            startup_volume: BTreeMap::new(),
            presets: BTreeMap::new(),
            audio: BTreeMap::new(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        std::fs::read_to_string(PATH)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Writes a temporary file and renames it, so a power cut keeps the old file.
    pub fn save(&self) {
        if let Some(d) = Path::new(PATH).parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let tmp = format!("{}.tmp", PATH);
        if let Ok(s) = serde_json::to_string_pretty(self) {
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, PATH);
            }
        }
    }
}
