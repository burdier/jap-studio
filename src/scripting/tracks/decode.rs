//! Strict reading of references and fields; does not evaluate result metatables.
mod operations;
use crate::musical::{
    fx::{FxId, FxPlacement},
    track::{TrackId, TrackRef},
};
use mlua::{Table, Value};
pub(super) use operations::operations;

fn raw(row: &Table, key: &str) -> Result<Value, String> {
    row.raw_get(key).map_err(|e| format!("{key}: {e}"))
}

fn string(row: &Table, key: &str) -> Result<String, String> {
    match raw(row, key)? {
        Value::String(value) => value
            .to_str()
            .map(|v| v.to_string())
            .map_err(|e| e.to_string()),
        _ => Err(format!("{key} must be a string")),
    }
}

fn optional_string(row: &Table, key: &str, default: &str) -> Result<String, String> {
    if matches!(raw(row, key)?, Value::Nil) {
        Ok(default.into())
    } else {
        string(row, key)
    }
}

fn integer(row: &Table, key: &str) -> Result<i32, String> {
    match raw(row, key)? {
        Value::Integer(value) => i32::try_from(value).map_err(|_| format!("{key} out of range")),
        _ => Err(format!("{key} must be an integer")),
    }
}

fn number(row: &Table, key: &str) -> Result<f32, String> {
    let value = match raw(row, key)? {
        Value::Integer(value) => value as f64,
        Value::Number(value) => value,
        _ => return Err(format!("{key} must be a number")),
    };
    let value = value as f32;
    if value.is_finite() {
        Ok(value)
    } else {
        Err(format!("{key} must be finite"))
    }
}

fn boolean(row: &Table, key: &str) -> Result<bool, String> {
    match raw(row, key)? {
        Value::Boolean(value) => Ok(value),
        _ => Err(format!("{key} must be a boolean")),
    }
}

fn reference_value(value: Value) -> Result<TrackRef, String> {
    match value {
        Value::Integer(id) if id > 0 => u32::try_from(id)
            .map(TrackId)
            .map(TrackRef::Id)
            .map_err(|_| "Track ID out of range".into()),
        Value::String(handle) => {
            let handle = handle.to_str().map_err(|e| e.to_string())?.to_string();
            if handle.is_empty() {
                Err("Empty handle".into())
            } else {
                Ok(TrackRef::Handle(handle))
            }
        }
        _ => Err("Track reference: positive integer ID or handle".into()),
    }
}

fn reference(row: &Table, key: &str) -> Result<TrackRef, String> {
    reference_value(raw(row, key)?)
}

fn optional_reference(row: &Table, key: &str) -> Result<Option<TrackRef>, String> {
    match raw(row, key)? {
        Value::Nil => Ok(None),
        value => reference_value(value).map(Some),
    }
}

fn fx_id(row: &Table, key: &str) -> Result<FxId, String> {
    match raw(row, key)? {
        Value::Integer(id) if id > 0 => Ok(FxId(id as u64)),
        _ => Err(format!("{key}: positive integer FX ID required")),
    }
}

fn placement(row: &Table) -> Result<FxPlacement, String> {
    let inside = raw(row, "inside")?;
    let before = raw(row, "before")?;
    let after = raw(row, "after")?;
    let count = [inside.clone(), before.clone(), after.clone()]
        .into_iter()
        .filter(|value| !matches!(value, Value::Nil))
        .count();
    if count > 1 {
        return Err("Use only one of inside, before, or after".into());
    }
    if !matches!(inside, Value::Nil) {
        return fx_id(row, "inside").map(|id| FxPlacement::Inside(Some(id)));
    }
    if !matches!(before, Value::Nil) {
        return fx_id(row, "before").map(FxPlacement::Before);
    }
    if !matches!(after, Value::Nil) {
        return fx_id(row, "after").map(FxPlacement::After);
    }
    Ok(FxPlacement::Inside(None))
}

fn keys(row: &Table, allowed: &[&str]) -> Result<(), String> {
    if row.metatable().is_some() {
        return Err("Operations do not allow metatables".into());
    }
    for pair in row.pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|e| e.to_string())?;
        let Value::String(key) = key else {
            return Err("Non-string operation key".into());
        };
        let key = key.to_str().map_err(|e| e.to_string())?;
        if !allowed.contains(&key.as_ref()) {
            return Err(format!("Unknown field: {key}"));
        }
    }
    Ok(())
}
