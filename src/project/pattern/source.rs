//! Optional typed notation fields. Legacy projects have none.
use super::{LoroMap, err, read_i64};
use crate::{
    musical::{
        motion::Part,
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
    let t = layout.timing;
    save(map, "file_bpm", t.milli_bpm.into())?;
    save(
        map,
        "file_meter",
        t.meter.map_or(0, |m| {
            i64::from(m.numerator()) * 32 + i64::from(m.denominator())
        }),
    )?;
    save(
        map,
        "file_key",
        t.key
            .map_or(0, |(k, m)| i64::from(k + 8) + 15 * i64::from(m)),
    )?;
    save(map, "file_swing", t.swing.into())?;
    save(map, "file_performed", t.performed.into())?;
    save(map, "score_key", layout.fifths.into())?;
    save(map, "score_guitar", layout.guitar.into())?;
    save(map, "score_lead", layout.lead)?;
    save(map, "score_pickup", layout.pickup)
}

pub(super) fn read_layout(map: &LoroMap) -> Result<SourceLayout, String> {
    let m = number(map, "file_meter", 0, 1040)?;
    let k = number(map, "file_key", 0, 30)?;
    let timing = crate::musical::notation::ImportTiming {
        milli_bpm: number(map, "file_bpm", 0, 1000000)? as u32,
        meter: if m == 0 {
            None
        } else {
            Some(
                crate::musical::time::Meter::new((m / 32) as u8, (m % 32) as u8)
                    .map_err(|e| e.to_string())?,
            )
        },
        key: (k != 0).then_some((((k - 1) % 15 - 7) as i8, k > 15)),
        swing: number(map, "file_swing", 0, 750)? as u16,
        performed: number(map, "file_performed", 0, 1)? != 0,
    };
    Ok(SourceLayout {
        timing,
        fifths: number(map, "score_key", -7, 7)? as i8,
        guitar: number(map, "score_guitar", 0, 1)? != 0,
        lead: number(map, "score_lead", 0, 128 * PPQ)?,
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
    let part = match mark.part {
        None => 0,
        Some(Part::Melody) => 1,
        Some(Part::Backing) => 2,
        Some(Part::Other) => 3,
    };
    save(map, "performance_part", part)?;
    save(map, "score_voice", mark.voice.into())?;
    save(map, "score_written", mark.written)?;
    save(map, "score_gate", mark.gate)?;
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
        part: match number(map, "performance_part", 0, 3)? {
            1 => Some(Part::Melody),
            2 => Some(Part::Backing),
            3 => Some(Part::Other),
            _ => None,
        },
        lower,
        grace,
        written: number(map, "score_written", 0, 1_000_000 * PPQ)?,
        gate: number(map, "score_gate", 0, 1_000_000 * PPQ)?,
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

pub(super) fn write_changes(
    map: &LoroMap,
    p: &crate::musical::model::Pattern,
) -> Result<(), String> {
    if !p.meter_changes.is_empty() || map.get("file_meters").is_some() {
        let data = p
            .meter_changes
            .iter()
            .map(|(at, m)| format!("{at}:{}", m.label()))
            .collect::<Vec<_>>()
            .join(",");
        map.insert("file_meters", data.as_str()).map_err(err)?;
    }
    if !p.tempo_changes.is_empty() || map.get("file_tempos").is_some() {
        let data = p
            .tempo_changes
            .iter()
            .map(|(at, bpm)| format!("{at}:{bpm}"))
            .collect::<Vec<_>>()
            .join(",");
        map.insert("file_tempos", data.as_str()).map_err(err)?;
    }
    Ok(())
}
pub(super) fn read_changes(
    map: &LoroMap,
    p: &mut crate::musical::model::Pattern,
) -> Result<(), String> {
    if map.get("file_meters").is_some() {
        let mut last = 0;
        for entry in read_string(map, "file_meters")?.split_terminator(',') {
            let bad = "Invalid file meter map";
            let (t, m) = entry.split_once(':').ok_or(bad)?;
            let (n, d) = m.split_once('/').ok_or(bad)?;
            let at = t.parse::<i64>().map_err(|_| bad)?;
            if at <= last || at > 1_000_000 * PPQ || p.meter_changes.len() >= 4096 {
                return Err(bad.into());
            }
            let meter = crate::musical::time::Meter::new(
                n.parse().map_err(|_| bad)?,
                d.parse().map_err(|_| bad)?,
            )
            .map_err(|_| bad)?;
            p.meter_changes.push((at, meter));
            last = at;
        }
    }
    if map.get("file_tempos").is_none() {
        return Ok(());
    }
    let data = read_string(map, "file_tempos")?;
    let mut last = 0;
    for entry in data.split_terminator(',') {
        let bad = "Invalid file tempo map";
        let (at, bpm) = entry.split_once(':').ok_or(bad)?;
        let at = at.parse::<i64>().map_err(|_| bad)?;
        let bpm = bpm.parse::<u32>().map_err(|_| bad)?;
        if at <= last || !(1000..=1000000).contains(&bpm) || p.tempo_changes.len() >= 4097 {
            return Err(bad.into());
        }
        p.tempo_changes.push((at, bpm));
        last = at;
    }
    Ok(())
}
