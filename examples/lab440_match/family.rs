//! A conservative option for explicitly rejected sources. The lower
//! quartile of the same family sets a ceiling, never a substitute patch.
use super::{contour::sends, read_note, spectrum::Analyzer, voice::render};
use lab440_engine::devices::synth::SynthParams;
use std::{collections::HashMap, path::Path};

pub fn floors(rows: &[&str], manifest: &str, folder: &Path) -> HashMap<String, f32> {
    let analyzer = Analyzer::new();
    let mut groups: HashMap<String, Vec<f32>> = HashMap::new();
    for line in manifest.lines() {
        let mut f = line.split('\t');
        let Some(j) = f.next().and_then(|k| k.parse::<usize>().ok()) else {
            continue;
        };
        let Some(row) = rows.get(j) else { continue };
        let mut fields = row.split('\t');
        if f.next() != fields.next() || f.next() != Some("ok") {
            continue;
        }
        let Some(group) = fields.next() else { continue };
        let Some(samples) = read_note(&folder.join(format!("{j}.f32"))) else {
            continue;
        };
        let v = analyzer.measure(&samples);
        if v.rms > -70. {
            groups
                .entry(group.to_owned())
                .or_default()
                .push(v.presence());
        }
    }
    groups
        .into_iter()
        .filter_map(|(k, mut values)| {
            values.sort_by(f32::total_cmp);
            (values.len() >= 20).then(|| (k, values[values.len() / 4]))
        })
        .collect()
}
pub fn refine(analyzer: &Analyzer, p: &SynthParams, floor: f32) -> Option<SynthParams> {
    if p.preset_name
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .any(|s| matches!(s, "sub" | "sine" | "dark" | "muted" | "808"))
    {
        return None;
    }
    let before = analyzer.measure(&render(p, 48000));
    if before.rms < -70. || floor - before.presence() < 4. {
        return None;
    }
    let limit = floor.min(before.presence() + 6.);
    let mut winner = None;
    for gain in [0.05, 0.1, 0.17, 0.25, 0.36, 0.46] {
        let next = sends(p, [1. - gain * 0.4, 0., gain])?;
        let v = analyzer.measure(&render(&next, 48000));
        if v.presence() > limit + 0.3 {
            break;
        }
        if (v.rms - before.rms).abs() < 1.5
            && (v.body() - before.body()).abs() < 1.
            && (v.contour - before.contour).abs() < 2.
            && v.peak < 0.95
            && v.presence() > before.presence() + 1.5
        {
            winner = Some(next);
        }
    }
    winner
}
