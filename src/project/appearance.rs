//! Persistent track colors and frozen-track references in the `.loro` project document.
use super::ProjectDoc;
use crate::musical::track::TrackId;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectFrozenTrack {
    pub track_id: TrackId,
    pub wav_path: String,
    pub start_beat: f64,
}

impl ProjectDoc {
    pub fn track_colors(&self) -> Result<BTreeMap<TrackId, u32>, String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("track_colors");
        let mut colors = BTreeMap::new();
        for key in map.keys() {
            let Ok(raw_id) = key.parse::<u32>() else {
                continue;
            };
            let Some(Value(LoroValue::I64(rgb))) = map.get(&key) else {
                return Err("Invalid track color".into());
            };
            let rgb = u32::try_from(rgb)
                .ok()
                .filter(|v| *v <= 0x00FF_FFFF)
                .ok_or("Track color out of range")?;
            colors.insert(TrackId(raw_id), rgb);
        }
        Ok(colors)
    }

    pub fn set_track_colors(&self, colors: &BTreeMap<TrackId, u32>) -> Result<(), String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("track_colors");
        let existing_keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        let desired: BTreeMap<String, i64> = colors
            .iter()
            .map(|(id, rgb)| (id.0.to_string(), i64::from(*rgb & 0x00FF_FFFF)))
            .collect();
        for key in existing_keys {
            if !desired.contains_key(&key) {
                map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        for (key, rgb) in desired {
            let unchanged =
                matches!(map.get(&key), Some(Value(LoroValue::I64(prev))) if prev == rgb);
            if !unchanged {
                map.insert(&key, rgb).map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    pub fn frozen_tracks(&self) -> Result<Vec<ProjectFrozenTrack>, String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("frozen_tracks");
        let mut entries = Vec::new();
        for key in map.keys() {
            let Ok(raw_id) = key.parse::<u32>() else {
                continue;
            };
            let Some(Value(LoroValue::List(values))) = map.get(&key) else {
                return Err("Invalid frozen track entry".into());
            };
            let [LoroValue::String(wav_path), LoroValue::Double(start_beat)] = values.as_slice()
            else {
                return Err("Incomplete frozen track entry".into());
            };
            if !start_beat.is_finite() || *start_beat < 0.0 {
                return Err("Invalid frozen track beat".into());
            }
            entries.push(ProjectFrozenTrack {
                track_id: TrackId(raw_id),
                wav_path: wav_path.to_string(),
                start_beat: *start_beat,
            });
        }
        entries.sort_by_key(|e| e.track_id.0);
        Ok(entries)
    }

    pub fn set_frozen_tracks(&self, frozen: &[ProjectFrozenTrack]) -> Result<(), String> {
        use loro::{LoroValue, ValueOrContainer::Value};
        let map = self.doc.get_map("frozen_tracks");
        let existing_keys: Vec<String> = map.keys().map(|k| k.to_string()).collect();
        let mut desired: BTreeMap<String, (&str, f64)> = BTreeMap::new();
        for entry in frozen {
            if entry.start_beat.is_finite() && entry.start_beat >= 0.0 {
                desired.insert(
                    entry.track_id.0.to_string(),
                    (entry.wav_path.as_str(), entry.start_beat),
                );
            }
        }
        for key in existing_keys {
            if !desired.contains_key(&key) {
                map.delete(&key).map_err(|e| e.to_string())?;
            }
        }
        for (key, (wav_path, start_beat)) in desired {
            let unchanged = matches!(
                map.get(&key),
                Some(Value(LoroValue::List(values)))
                    if matches!(
                        values.as_slice(),
                        [LoroValue::String(prev_path), LoroValue::Double(prev_beat)]
                            if prev_path.as_str() == wav_path && (*prev_beat - start_beat).abs() < 1e-12
                    )
            );
            if !unchanged {
                let payload = vec![
                    LoroValue::String(wav_path.into()),
                    LoroValue::Double(start_beat),
                ];
                map.insert(&key, LoroValue::List(payload.into()))
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }
}
