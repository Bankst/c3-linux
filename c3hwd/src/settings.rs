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

/// An entry of a preset that is not a signal: the mix levels
/// (out.*.source_level and out.*.mic_level) have 0 dB at wire 100. A
/// preset without it is from an older c3hwd that had them 10 dB higher.
/// It is in the preset and not in the settings, because an older c3hwd in
/// the other system slot keeps it, and ignores it as an unknown signal.
const PRESET_MARK: &str = "mix_levels_0db_at_100";

/// Marks the values of a new preset.
pub fn mark_preset(mut vals: BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    vals.insert(PRESET_MARK.into(), Value::Bool(true));
    vals
}

/// The signals of a preset, with the mix levels of an old preset converted.
pub fn preset_values(mut vals: BTreeMap<String, Value>) -> BTreeMap<String, Value> {
    if vals.remove(PRESET_MARK).is_some() {
        return vals;
    }
    for (name, v) in vals.iter_mut() {
        if name.ends_with(".source_level") || name.ends_with(".mic_level") {
            if let Some(db) = v.as_f64() {
                *v = Value::from((db * 10.0 - 100.0).round() / 10.0);
            }
        }
    }
    vals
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn old_presets_get_the_new_scale() {
        let old: BTreeMap<String, Value> = [("out.analog.source_level", json!(10.0)), ("out.analog.mic_level", json!(-6.5)), ("out.analog.master_volume", json!(-20.0)), ("out.analog.mute", json!(false))]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect();
        let new = preset_values(old.clone());
        assert_eq!(new["out.analog.source_level"], json!(0.0));
        assert_eq!(new["out.analog.mic_level"], json!(-16.5));
        assert_eq!(new["out.analog.master_volume"], json!(-20.0));
        assert_eq!(new["out.analog.mute"], json!(false));
        assert_eq!(preset_values(mark_preset(old.clone())), old);
    }
}
