//! Reject gaps or hidden rows outside the sequence validated by Rust.
use mlua::{Table, Value};

pub(super) fn length(table: &Table, max: usize) -> Result<usize, String> {
    let length = table.raw_len();
    if length > max {
        return Err(format!("Array exceeds {max} rows"));
    }
    let mut count = 0;
    for pair in table.pairs::<Value, Value>() {
        let (key, _) = pair.map_err(|e| e.to_string())?;
        if !matches!(key, Value::Integer(index) if index >= 1 && index as u64 <= length as u64) {
            return Err("Array must use consecutive indices starting at 1".into());
        }
        count += 1;
        if count > max {
            return Err(format!("Array exceeds {max} rows"));
        }
    }
    if count != length {
        return Err("Array contains gaps".into());
    }
    Ok(length)
}
