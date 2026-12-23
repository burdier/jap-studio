//! Offline drum loop analysis. The source file is never used as a playback dependency.
mod drums;
mod hats;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Focus {
    #[default]
    Kit,
    Hats,
    Kick,
    Snare,
}

use elevate::{
    StereoFrame,
    musical::{
        groove::{Grid, Template},
        time::{Meter, PPQ},
    },
};

pub(crate) const MAX_SECONDS: u32 = 60;

pub(crate) struct Analysis {
    pub template: Template,
    pub bars: u8,
    pub bpm: f64,
    pub hits: usize,
}

/// Map the exact loop boundaries to musical time. The project tempo is
/// only a hint for choosing a bar count. It never alters the loop phase.
pub(crate) fn analyze(
    focus: Focus,
    name: &str,
    frames: &[StereoFrame],
    rate: u32,
    meter: Meter,
    tempo: f64,
    bars: u8,
    grid: Grid,
) -> Option<Analysis> {
    if !(8_000..=384_000).contains(&rate)
        || frames.len() < rate as usize / 4
        || frames.len() > rate as usize * MAX_SECONDS as usize
    {
        return None;
    }
    let secs = frames.len() as f64 / f64::from(rate);
    let bar = meter.ticks_per_bar();
    let bpm_per_bar = 60. * bar as f64 / (PPQ as f64 * secs);
    let bars = match bars {
        0 => [1u8, 2, 4, 8, 16].into_iter().min_by(|a, b| {
            let cost = |n: u8| {
                (bpm_per_bar * f64::from(n) / tempo.clamp(20., 400.))
                    .ln()
                    .abs()
            };
            cost(*a).total_cmp(&cost(*b))
        })?,
        1 | 2 | 4 | 8 | 16 => bars,
        _ => return None,
    };
    let period = bar * i64::from(bars);
    let bpm = bpm_per_bar * f64::from(bars);
    if !(19.9..=400.1).contains(&bpm) || period > 512 * (PPQ / 4) {
        return None;
    }
    let mut hits = match focus {
        Focus::Kit => detect(frames, rate),
        Focus::Hats => hats::detect(frames, rate),
        Focus::Kick | Focus::Snare => drums::detect(frames, rate, focus),
    };
    if hits.len() < 2 {
        return None;
    }
    // Match the distribution of attack levels, not the mastering level.
    // Restrict the influence of a lone loud kick on quiet subdivisions.
    let mut levels: Vec<_> = hits.iter().map(|(_, level)| *level).collect();
    levels.sort_unstable_by(f32::total_cmp);
    let center = levels[levels.len() / 2];
    let attacks = hits
        .drain(..)
        .map(|(frame, level)| {
            let tick = (frame as f64 * period as f64 / frames.len() as f64).round() as i64;
            let db = 20. * (level / center).max(1e-5).log10();
            (tick, (80. + (db * 2.).clamp(-32., 32.)).round() as i64)
        })
        .collect::<Vec<_>>();
    let hits = attacks.len();
    let template = Template::from_attacks(name, grid, period, attacks)?;
    if template.slots().iter().flatten().count() < 2 {
        return None;
    }
    Some(Analysis {
        template,
        bars,
        bpm,
        hits,
    })
}

/// Short, independent bass / body / treble envelopes let a quiet hat emerge
/// during the kick tail. Track energy per channel to avoid phase cancellation.
pub(crate) fn detect(frames: &[StereoFrame], rate: u32) -> Vec<(usize, f32)> {
    let sr = rate as f32;
    let coeff = |f: f32| 1. - (-std::f32::consts::TAU * f / sr).exp();
    let (a, b) = (coeff(170.), coeff(2400.));
    let hop = (sr / 1000.).round() as usize;
    let mut low = [0.; 2];
    let mut mid = [0.; 2];
    let mut peak = [0f32; 3];
    let mut levels = Vec::with_capacity(frames.len().div_ceil(hop));
    for chunk in frames.chunks(hop) {
        let mut energy = [0f32; 3];
        for frame in chunk {
            for ch in 0..2 {
                let x = frame[ch];
                low[ch] += a * (x - low[ch]);
                mid[ch] += b * (x - mid[ch]);
                let bands = [low[ch], mid[ch] - low[ch], x - mid[ch]];
                for (e, v) in energy.iter_mut().zip(bands) {
                    *e += v * v;
                }
            }
        }
        for k in 0..3 {
            energy[k] = (energy[k] / (2 * hop) as f32).sqrt();
            peak[k] = peak[k].max(energy[k]);
        }
        levels.push(energy);
    }
    let loudest = peak.into_iter().fold(0f32, f32::max);
    if !loudest.is_finite() || loudest < 1e-5 {
        return vec![];
    }
    let mut hits = Vec::new();
    let mut i = 0;
    while i < levels.len() {
        let before = &levels[i.saturating_sub(23)..i];
        let after = &levels[i..(i + 6).min(levels.len())];
        let mut attack = None;
        for k in 0..3 {
            let prev = before.iter().map(|v| v[k]).fold(0f32, f32::max);
            let next = after.iter().map(|v| v[k]).fold(0f32, f32::max);
            let floor = (peak[k] * 0.043).max(loudest * 0.008);
            if next > floor && next > prev * 1.85 {
                let gate = (prev * 1.35).max(next * 0.12);
                let offset = after.iter().position(|v| v[k] >= gate).unwrap_or(0);
                attack = Some(attack.map_or(offset, |n: usize| n.min(offset)));
            }
        }
        let Some(offset) = attack else {
            i += 1;
            continue;
        };
        let onset = i + offset;
        let region = &levels[onset..(onset + 22).min(levels.len())];
        let mut energy = 0.;
        for k in 0..3 {
            let base = before.iter().map(|v| v[k]).fold(0f32, f32::max);
            let amplitude = region.iter().map(|v| v[k]).fold(0f32, f32::max);
            energy += (amplitude - base).max(0.).powi(2);
        }
        hits.push((onset * hop, energy.sqrt().max(loudest * 0.001)));
        i = onset + 42;
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    fn pattern(sr: u32, volume: f32) -> Vec<StereoFrame> {
        let mut v = vec![[0.; 2]; sr as usize * 2];
        for beat in 0..4 {
            for (shift, amp, f) in [(0., 1., 80.), (1. / 3., 0.35, 6000.)] {
                let start = ((beat as f64 * 0.5 + shift) * sr as f64).round() as usize;
                for (i, s) in v[start..].iter_mut().enumerate() {
                    let t = i as f32 / sr as f32;
                    let x = amp * volume * (t * TAU * f).sin() * (-t * 12.).exp();
                    s[0] += x;
                    s[1] -= x;
                }
            }
        }
        v
    }
    #[test]
    fn drum_loop_preserves_swing_and_accents_across_levels_and_rates() {
        for sr in [44100, 48000, 96000] {
            for gain in [0.005, 0.95] {
                let signal = pattern(sr, gain);
                let a = analyze(
                    Focus::Kit,
                    "loop",
                    &signal,
                    sr,
                    Meter::default(),
                    98.,
                    0,
                    Grid::Auto,
                )
                .unwrap();
                assert_eq!(a.bars, 1);
                assert_eq!(a.bpm, 120.);
                assert_eq!(a.hits, 8);
                assert_eq!(a.template.division(), 8);
                assert_eq!(a.template.swing(), Some(67));
                let steps = a.template.slots();
                for pair in steps.chunks_exact(2) {
                    let (kick, hat) = (pair[0].unwrap(), pair[1].unwrap());
                    assert!(kick.offset.abs() <= 3 && (hat.offset - 160).abs() <= 3);
                    assert!(kick.accent > 0 && hat.accent < 0);
                }
            }
        }
    }
    #[test]
    fn manual_length_places_quiet_attacks_without_inventing_a_downbeat() {
        let mut v = vec![[0., 0.]; 192000];
        for n in [6000, 12000, 18000, 32000, 96000, 102000] {
            v[n] = [0.4, 0.];
        }
        let a = analyze(
            Focus::Kit,
            "loop",
            &v,
            48000,
            Meter::default(),
            60.,
            2,
            Grid::Sixteenth,
        )
        .unwrap();
        assert_eq!(a.hits, 6);
        assert_eq!(a.bars, 2);
        assert_eq!(a.template.slots().len(), 32);
        assert!(a.template.slots()[0].is_none());
        assert!(a.template.slots()[16].is_some());
    }
    #[test]
    fn silence_and_single_hits_do_not_create_grooves() {
        let mut v = vec![[0.; 2]; 96000];
        for i in [None, Some(23000)] {
            if let Some(i) = i {
                v[i] = [1., 1.];
            }
            assert!(
                analyze(
                    Focus::Kit,
                    "blank",
                    &v,
                    48000,
                    Meter::default(),
                    120.,
                    0,
                    Grid::Auto
                )
                .is_none()
            );
        }
    }
}
