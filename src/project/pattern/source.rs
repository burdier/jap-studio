//! Optional typed notation fields. Legacy projects have none.
use super::{LoroMap, err, read_i64};
use crate::{
    musical::{
        notation::{SourceLayout, SourceMark},
        time::PPQ,
    },
    project::track::read_string,
};

fn save(map: &LoroMap, key: &str, value: i64) -> Result<(), String> {
    if value != 0 || map.get(key).is_some() {
        map.insert(key, value).map_err(err)?;
    }
    Ok(())
}

fn number(map: &LoroMap, key: &str, min: i64, max: i64) -> Result<i64, String> {
    if map.get(key).is_none() {
        return Ok(0);
    }
    let value = read_i64(map, key)?;
    if !(min..=max).contains(&value) {
        return Err(format!("Invalid notation field {key}"));
    }
    Ok(value)
}

pub(super) fn write_layout(map: &LoroMap, layout: SourceLayout) -> Result<(), String> {
    save(map, "score_key", layout.fifths.into())?;
    save(map, "score_guitar", layout.guitar.into())?;
    save(map, "score_pickup", layout.pickup)
}

pub(super) fn read_layout(map: &LoroMap) -> Result<SourceLayout, String> {
    Ok(SourceLayout {
        fifths: number(map, "score_key", -7, 7)? as i8,
        guitar: number(map, "score_guitar", 0, 1)? != 0,
        pickup: number(map, "score_pickup", 0, 128 * PPQ)?,
    })
}

pub(super) fn write_note(map: &LoroMap, source: Option<&SourceMark>) -> Result<(), String> {
    if source.is_none() && map.get("score_source").is_none() {
        return Ok(());
    }
    let default = SourceMark::default();
    let mark = source.unwrap_or(&default);
    let hand = match mark.lower {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    };
    let flags = hand + i64::from(mark.breath) * 4 + i64::from(mark.upward) * 8;
    map.insert("score_source", flags).map_err(err)?;
    save(map, "score_voice", mark.voice.into())?;
    save(map, "score_grace", mark.grace.into())?;
    if !mark.syllable.is_empty() || map.get("score_lyric").is_some() {
        map.insert("score_lyric", mark.syllable.as_str())
            .map_err(err)?;
    }
    Ok(())
}

pub(super) fn read_note(map: &LoroMap) -> Result<Option<SourceMark>, String> {
    if map.get("score_source").is_none() {
        return Ok(None);
    }
    let bits = number(map, "score_source", 0, 15)?;
    let lower = match bits & 3 {
        0 => None,
        1 => Some(false),
        2 => Some(true),
        _ => return Err("Invalid staff".into()),
    };
    let grace = number(map, "score_grace", 0, 128)? as u16;
    if grace != 0 && !grace.is_power_of_two() {
        return Err("Invalid grace note".into());
    }
    let mark = SourceMark {
        lower,
        grace,
        voice: number(map, "score_voice", 0, 255)? as u8,
        breath: bits & 4 != 0,
        upward: bits & 8 != 0,
        syllable: if map.get("score_lyric").is_some() {
            SourceMark::lyric(&read_string(map, "score_lyric")?)?
        } else {
            String::new()
        },
    };
    Ok((mark != SourceMark::default()).then_some(mark))
}
