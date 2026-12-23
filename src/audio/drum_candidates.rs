//! Offline one-shot search for Hay Chop. Names narrow a large library, but only
//! measured audio decides the order. Scores are distances, not probabilities.
use super::{
    AudioFile,
    sample_analysis::{SampleProfile, analyze_frames},
    sampler::{SampleAsset, chop_bounds},
};
use elevate::{
    StereoFrame,
    devices::sampler::SamplerParams,
    explorer::{EntryKind, read_directory},
};
use std::{
    collections::{HashSet, VecDeque},
    ops::Range,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

const MAX_FILES: usize = 32_768;
const MAX_DECODE: usize = 192;
const RESULTS: usize = 12;

#[derive(Default)]
pub(crate) struct Matches {
    pub files: Vec<PathBuf>,
    pub role: &'static str,
    pub analyzed: usize,
}

/// Compare *relative* energy, pitch colour and envelope, independent of recording level.
pub(crate) fn match_distance(a: &SampleProfile, b: &SampleProfile) -> f32 {
    let bands = |p: &SampleProfile| {
        let b = &p.bands;
        [b.sub_pct, b.low_pct, b.mid_pct, b.high_pct]
    };
    let spectrum: f32 = bands(a)
        .into_iter()
        .zip(bands(b))
        .map(|(x, y)| (x.sqrt() - y.sqrt()).powi(2))
        .sum();
    let log_diff =
        |x: f32, y: f32, floor: f32| ((x + floor) / (y + floor)).log2().abs().min(4.) / 4.;
    let brightness = log_diff(a.spectral_centroid_hz, b.spectral_centroid_hz, 50.);
    let attack = log_diff(a.attack_ms, b.attack_ms, 1.);
    let decay = log_diff(a.decay_ms, b.decay_ms, 10.);
    0.5 * (spectrum / 200.).sqrt()
        + 0.2 * brightness
        + 0.10 * (a.transient_strength - b.transient_strength).abs()
        + 0.08 * attack
        + 0.12 * decay
}

pub(crate) fn pad_range(
    asset: &SampleAsset,
    params: &SamplerParams,
    pad: usize,
) -> Result<Range<usize>, String> {
    let edges = chop_bounds(asset, params);
    let edge = edges
        .windows(2)
        .nth(pad)
        .filter(|e| e[0] < e[1])
        .ok_or("Select a longer pad")?;
    Ok(edge[0]..edge[1])
}

fn trimmed_onset(data: &[StereoFrame], rate: u32) -> Option<usize> {
    // Trim at most a quarter second of leading silence. Preserve 1 ms of the onset.
    let head = &data[..data.len().min(rate as usize / 4)];
    let level = head.iter().flatten().fold(0f32, |max, x| max.max(x.abs()));
    if level < 0.0001 {
        return None;
    }
    head.iter()
        .position(|[l, r]| l.abs().max(r.abs()) >= 0.005 * level)
        .map(|at| at.saturating_sub(rate as usize / 1000))
}

fn profile(data: &[StereoFrame], rate: u32) -> Option<SampleProfile> {
    // A long ringing tail should not outweigh the sound of the strike.
    let onset = trimmed_onset(data, rate)?;
    let head = &data[onset..data.len().min(onset + rate as usize * 3 / 4)];
    if head.len() < rate as usize / 200 {
        return None;
    }
    let p = analyze_frames(head, rate);
    (p.spectral_centroid_hz > 0.).then_some(p)
}

fn filename_group(path: &Path, query: &SampleProfile) -> usize {
    let text = path.to_string_lossy().to_ascii_lowercase();
    let hints: &[&str] = if query.bands.low_pct + query.bands.sub_pct >= 62. {
        &["kick", "808", "bass drum", "bombo"]
    } else if query.bands.high_pct >= 45. || query.spectral_centroid_hz >= 4500. {
        &["hat", "shaker", "cymbal", "ride", "crash", " hh", "/hh"]
    } else {
        &["snare", "clap", "rim", "caja", "perc", "tom"]
    };
    if hints.iter().any(|hint| text.contains(hint)) {
        0
    } else if [
        "drum", "kit", "shot", "kick", "hat", "clap", "snare", "perc",
    ]
    .iter()
    .any(|hint| text.contains(hint))
    {
        1
    } else {
        2
    }
}

fn shortlist(
    roots: Vec<PathBuf>,
    query: &SampleProfile,
    source: &Path,
    cancelled: &AtomicBool,
) -> Vec<PathBuf> {
    let mut pending = VecDeque::from(roots);
    let mut seen = HashSet::new();
    let mut bins = [Vec::new(), Vec::new(), Vec::new()];
    let mut visited = 0;
    'scan: while let Some(dir) = pending.pop_front() {
        if cancelled.load(Ordering::Relaxed) || seen.len() >= 4096 {
            break;
        }
        if !seen.insert(dir.clone()) {
            continue;
        }
        let Ok(entries) = read_directory(&dir) else {
            continue;
        };
        for entry in entries {
            visited += 1;
            if visited > MAX_FILES {
                break 'scan;
            }
            match entry.kind {
                EntryKind::Directory => pending.push_back(entry.path),
                EntryKind::Audio if entry.path != source => {
                    let bin = filename_group(&entry.path, query);
                    bins[bin].push(entry.path);
                }
                _ => {}
            }
        }
    }
    // Spread reads across packs and reserve space for unnamed one-shots.
    let mut pick = Vec::new();
    let mut budget = MAX_DECODE;
    for (i, bin) in bins.iter().enumerate() {
        let reserve = match i {
            0 => (MAX_DECODE / 3).min(bins[1].len() + bins[2].len()),
            1 => (MAX_DECODE / 8).min(bins[2].len()),
            _ => 0,
        };
        let take = bin.len().min(budget.saturating_sub(reserve));
        for n in 0..take {
            pick.push(bin[n * bin.len() / take].clone());
        }
        budget -= take;
    }
    // Redistribute any reserved slots when one group is missing.
    if budget > 0 {
        for path in bins.into_iter().flatten() {
            if pick.len() == MAX_DECODE {
                break;
            }
            if !pick.contains(&path) {
                pick.push(path);
            }
        }
    }
    pick
}

pub(crate) fn search(
    roots: Vec<PathBuf>,
    source: &SampleAsset,
    params: &SamplerParams,
    pad: usize,
    cancelled: &AtomicBool,
) -> Result<Matches, String> {
    let data = &source.file.frames[pad_range(source, params, pad)?];
    let target =
        profile(data, source.file.sample_rate).ok_or("Select a pad with an audible hit")?;
    let source_path = source.file.source_path.as_deref().unwrap_or(&source.source);
    let mut ranked = Vec::new();
    let mut seen = HashSet::new();
    for path in shortlist(roots, &target, source_path, cancelled) {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Search cancelled".into());
        }
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 6 * 1024 * 1024)
        {
            continue;
        }
        let Ok(file) = AudioFile::decode_bounded(&path, Some(4)) else {
            continue;
        };
        if file.source_path.as_deref() == Some(source_path)
            || !seen.insert(file.source_path.clone())
        {
            continue;
        }
        let Some(sound) = profile(&file.frames, file.sample_rate) else {
            continue;
        };
        ranked.push((match_distance(&target, &sound), path));
    }
    if ranked.is_empty() {
        return Err("No short hits found · add a drum folder in Browser".into());
    }
    ranked.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    Ok(Matches {
        role: target.role_hint,
        analyzed: ranked.len(),
        files: ranked.into_iter().take(RESULTS).map(|(_, p)| p).collect(),
    })
}

/// Audition and replacement use the very same peak-matched, length-limited hit.
/// A long hit fades inside the pad. A short one leaves silence until the next pad.
pub(crate) fn render_hit(
    asset: &SampleAsset,
    pad: Range<usize>,
    path: &Path,
) -> Result<Vec<StereoFrame>, String> {
    let source = &asset.file.frames[pad.clone()];
    let candidate = AudioFile::decode_bounded(path, Some(4))?;
    let rate = asset.file.sample_rate;
    if !(8000..=384_000).contains(&candidate.sample_rate) || !(8000..=384_000).contains(&rate) {
        return Err("Unsupported sample rate".into());
    }
    let mut data = if candidate.sample_rate == rate {
        candidate.frames
    } else {
        super::export::resample(&candidate.frames, candidate.sample_rate, rate)?
    };
    let onset = trimmed_onset(&data, rate).ok_or("This hit starts with silence")?;
    data.drain(..onset);
    data.truncate(source.len());
    let peak = |f: &[StereoFrame]| f.iter().flatten().fold(0f32, |p, s| p.max(s.abs()));
    let amplitude = peak(&data);
    if amplitude < 0.0001 || data.is_empty() {
        return Err("This hit is silent inside the pad".into());
    }
    let gain = peak(source).min(1.) / amplitude;
    let len = data.len();
    let fade = (rate as usize / 500).min(len / 3).max(1);
    for (i, frame) in data.iter_mut().enumerate() {
        let tail = ((len - 1 - i) as f32 / fade as f32).min(1.);
        for s in frame {
            *s *= gain * tail;
        }
    }
    Ok(data)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn strike(hz: f32, level: f32) -> Vec<StereoFrame> {
        (0..7200)
            .map(|i| {
                let t = i as f32 / 48000.;
                [(t * std::f32::consts::TAU * hz).sin() * level * (-30. * t).exp(); 2]
            })
            .collect()
    }
    #[test]
    fn close_drums_beat_louder_but_different_timbres() {
        let p = |hz, level| profile(&strike(hz, level), 48000).unwrap();
        let q = p(60., 0.7);
        assert!(match_distance(&q, &p(70., 0.02)) < match_distance(&q, &p(8500., 0.7)));
        assert!(match_distance(&q, &p(60., 0.07)) < 0.01);
        assert!(profile(&[[0.; 2]; 2048], 48000).is_none());
    }
    #[test]
    fn target_is_the_clicked_slice_even_when_trimmed() {
        let asset = SampleAsset::from_frames(strike(110., 0.2), 48000);
        let mut params = SamplerParams::new_chop();
        params.chop.as_mut().unwrap().snap = false;
        params.set(elevate::devices::sampler::START, 25.);
        assert_eq!(pad_range(&asset, &params, 1).unwrap(), 2700..3600);
        assert!(pad_range(&asset, &params, 6).is_err());
    }
}
