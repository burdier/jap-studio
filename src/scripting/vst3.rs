//! One VST3 action per script: Lua describes data; the host validates and executes by ID.
use crate::musical::{
    fx::{FxId, FxKind},
    track::{TrackDevice, TrackId, TrackSnapshot},
};
use mlua::{Table, Value, chunk::ChunkMode};
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, PartialEq)]
pub enum VstAction {
    InstrumentLoad {
        track: TrackId,
        path: String,
        class: Option<String>,
    },
    EffectLoad {
        track: TrackId,
        path: String,
        after: Option<FxId>,
    },
    EffectToggle {
        track: TrackId,
        fx: FxId,
    },
    EffectRemove {
        track: TrackId,
        fx: FxId,
    },
    EffectRename {
        track: TrackId,
        fx: FxId,
        name: String,
    },
    TrackLevel {
        track: TrackId,
        value: i32,
    },
    TrackPan {
        track: TrackId,
        value: i32,
    },
}

#[derive(Debug, Clone)]
pub struct VstPlan {
    pub origin: TrackSnapshot,
    pub action: VstAction,
}

pub fn build_action(source: &str, snapshot: &TrackSnapshot) -> Result<VstPlan, String> {
    if source.len() > super::sandbox::MAX_SOURCE_BYTES {
        return Err("Lua script exceeds 256 KiB".into());
    }
    let lua = super::sandbox::new().map_err(|e| e.to_string())?;
    lua.globals()
        .raw_set("tracks", super::tracks::encode::snapshot(&lua, snapshot)?)
        .map_err(|e| e.to_string())?;
    lua.globals()
        .raw_set("track_revision", snapshot.revision)
        .map_err(|e| e.to_string())?;
    let row: Table = lua
        .load(source)
        .set_mode(ChunkMode::Text)
        .eval()
        .map_err(|e| format!("Lua VST3: {e}"))?;
    if row.metatable().is_some() {
        return Err("VST3 action does not allow a metatable".into());
    }
    let op = string(&row, "op")?;
    let track = TrackId(positive(&row, "track")?);
    let entry = snapshot
        .get(track)
        .ok_or("Specified track does not exist")?;
    let action = match op.as_str() {
        "instrument.load" => {
            keys(&row, &["op", "track", "path", "class"])?;
            if !entry.track.accepts_clips() {
                return Err("Instrument requires an audio or MIDI track".into());
            }
            VstAction::InstrumentLoad {
                track,
                path: path(&row)?,
                class: optional_string(&row, "class")?,
            }
        }
        "effect.load" => {
            keys(&row, &["op", "track", "path", "after"])?;
            if !entry.track.accepts_clips() {
                return Err("Effect requires an audio or MIDI track".into());
            }
            let after = optional_fx(&row, "after")?;
            if after.is_some_and(|id| {
                entry
                    .track
                    .chain
                    .find(id)
                    .is_none_or(|node| node.children().is_some())
            }) {
                return Err("Connection requires an existing effect on that track".into());
            }
            VstAction::EffectLoad {
                track,
                path: path(&row)?,
                after,
            }
        }
        "effect.toggle" | "effect.remove" | "effect.rename" => {
            if op == "effect.rename" {
                keys(&row, &["op", "track", "fx", "name"])?;
            } else {
                keys(&row, &["op", "track", "fx"])?;
            }
            let fx = FxId(u64::from(positive(&row, "fx")?));
            let node = entry
                .track
                .chain
                .find(fx)
                .ok_or("Specified FX does not exist")?;
            if !matches!(
                &node.kind,
                FxKind::Effect {
                    plugin_id: TrackDevice::Vst3 { .. },
                    ..
                }
            ) {
                return Err("Action requires a VST3 effect".into());
            }
            match op.as_str() {
                "effect.toggle" => VstAction::EffectToggle { track, fx },
                "effect.remove" => VstAction::EffectRemove { track, fx },
                _ => {
                    let name = string(&row, "name")?;
                    if name.trim().is_empty()
                        || name.len() > 128
                        || name.contains(['\n', '\r', '\0'])
                    {
                        return Err("Invalid FX name".into());
                    }
                    VstAction::EffectRename { track, fx, name }
                }
            }
        }
        "track.level" | "track.pan" => {
            keys(&row, &["op", "track", "value"])?;
            let value = integer(&row, "value")?;
            if op == "track.level" {
                if !(0..=100).contains(&value) {
                    return Err("Level out of range (0–100)".into());
                }
                VstAction::TrackLevel { track, value }
            } else {
                if !(0..=100).contains(&value) {
                    return Err("Pan out of range (0–100)".into());
                }
                VstAction::TrackPan { track, value }
            }
        }
        _ => return Err("Unknown VST3 action".into()),
    };
    Ok(VstPlan {
        origin: snapshot.clone(),
        action,
    })
}

fn raw(row: &Table, key: &str) -> Result<Value, String> {
    row.raw_get(key).map_err(|e| format!("{key}: {e}"))
}
fn string(row: &Table, key: &str) -> Result<String, String> {
    match raw(row, key)? {
        Value::String(value) => value
            .to_str()
            .map(|s| s.to_string())
            .map_err(|e| e.to_string()),
        _ => Err(format!("{key} must be a string")),
    }
}
fn optional_string(row: &Table, key: &str) -> Result<Option<String>, String> {
    if matches!(raw(row, key)?, Value::Nil) {
        Ok(None)
    } else {
        string(row, key).map(Some)
    }
}
fn integer(row: &Table, key: &str) -> Result<i32, String> {
    match raw(row, key)? {
        Value::Integer(value) => i32::try_from(value).map_err(|_| format!("{key} out of range")),
        _ => Err(format!("{key} must be an integer")),
    }
}
fn positive(row: &Table, key: &str) -> Result<u32, String> {
    let value = integer(row, key)?;
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| format!("{key} must be a positive integer"))
}
fn optional_fx(row: &Table, key: &str) -> Result<Option<FxId>, String> {
    if matches!(raw(row, key)?, Value::Nil) {
        Ok(None)
    } else {
        Ok(Some(FxId(u64::from(positive(row, key)?))))
    }
}
fn path(row: &Table) -> Result<String, String> {
    let path = string(row, "path")?;
    if path.trim().is_empty() || path.contains('\0') {
        Err("Invalid VST3 path".into())
    } else {
        Ok(path)
    }
}
fn keys(row: &Table, allowed: &[&str]) -> Result<(), String> {
    for pair in row.clone().pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|e| e.to_string())?;
        let Value::String(key) = key else {
            return Err("Non-string action key".into());
        };
        if !allowed.contains(&key.to_str().map_err(|e| e.to_string())?.as_ref()) {
            return Err("Unknown VST3 field".into());
        }
    }
    Ok(())
}
