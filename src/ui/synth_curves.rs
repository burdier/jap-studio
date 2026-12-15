//! Pure preview curve samplers for Vital-style wavetable, filter, ADSR, and LFO graphs.
use elevate::devices::synth::{CustomWavetable, FilterKind, LfoShape, WarpMode, WavetableKind};
use std::f32::consts::{PI, TAU};

pub(in crate::ui) fn sample_wavetable_preview(
    kind: WavetableKind,
    custom: Option<&CustomWavetable>,
    frame: f32,
    warp_mode: WarpMode,
    warp: f32,
    out: &mut [f32; 96],
) {
    let pos = frame.clamp(0.0, 1.0);
    let warp_amt = warp.clamp(0.0, 1.0);
    if let Some(wt) = custom {
        let f_pos = pos * (wt.frames.len().saturating_sub(1)) as f32;
        let f0 = (f_pos.floor() as usize).min(wt.frames.len().saturating_sub(1));
        let f1 = (f0 + 1).min(wt.frames.len().saturating_sub(1));
        let frac = f_pos - f0 as f32;
        let len = wt.frames[f0].len().max(1);
        for (i, dst) in out.iter_mut().enumerate() {
            let p = warp_phase(i as f32 / 96.0, warp_mode, warp_amt);
            let idx = ((p * len as f32) as usize) % len;
            let a = wt.frames[f0][idx];
            let b = wt.frames[f1][idx];
            let v = a + (b - a) * frac;
            *dst = match warp_mode {
                WarpMode::Fold => (v * (1.0 + warp_amt * 3.0)).sin(),
                WarpMode::RingMod => v * (p * TAU * (1.0 + warp_amt * 3.0)).sin(),
                _ => v,
            }
            .clamp(-1.0, 1.0);
        }
        return;
    }

    for (i, dst) in out.iter_mut().enumerate() {
        let p = warp_phase(i as f32 / 96.0, warp_mode, warp_amt);
        let raw = match kind {
            WavetableKind::BasicShapes => {
                let sine = (p * TAU).sin();
                let tri = 4.0 * (p - 0.5).abs() - 1.0;
                let saw = p * 2.0 - 1.0;
                let sq = if p < 0.5 { 1.0 } else { -1.0 };
                if pos < 0.333 {
                    let t = pos * 3.0;
                    sine + (tri - sine) * t
                } else if pos < 0.666 {
                    let t = (pos - 0.333) * 3.0;
                    tri + (saw - tri) * t
                } else {
                    let t = (pos - 0.666) * 3.0;
                    saw + (sq - saw) * t
                }
            }
            WavetableKind::AnalogWarm => {
                let saw = p * 2.0 - 1.0;
                let pulse = if p < (0.5 - pos * 0.34) { 0.85 } else { -0.85 };
                (saw * (1.0 - pos * 0.5) + pulse * pos * 0.65).tanh()
            }
            WavetableKind::DigitalGlass => {
                ((p * TAU).sin() + pos * 0.65 * (p * TAU * (2.0 + pos * 5.0)).sin()) * 0.72
            }
            WavetableKind::VocalFormant => {
                let form = 2.0 + pos * 5.0;
                ((p * TAU).sin() * 0.5 + (p * TAU * form).sin() * 0.45 * (1.0 - (p - 0.5).abs()))
                    .clamp(-1.0, 1.0)
            }
            WavetableKind::GrowlBass => {
                let h = 2.0 + pos * 8.0;
                let saw = p * 2.0 - 1.0;
                (saw * 0.5 + (p * TAU * h).sin() * 0.45 + (p * TAU * (h * 0.5)).cos() * 0.25).tanh()
            }
            WavetableKind::OrganBell => {
                (p * TAU).sin() * 0.5
                    + (p * TAU * 2.0).sin() * 0.32
                    + (p * TAU * 3.0).sin() * (0.2 + pos * 0.25)
                    + (p * TAU * 6.0).sin() * (pos * 0.28)
            }
            WavetableKind::PluckString => {
                let comb = (PI * (0.14 + pos * 0.34)).sin();
                (p * TAU).sin() * 0.55 + (p * TAU * 2.0).sin() * 0.3 * comb + (p * 2.0 - 1.0) * 0.25
            }
            WavetableKind::HarshFold => {
                ((p * TAU).sin() * (1.2 + pos * 3.8) + (p * TAU * 2.0).sin() * 0.35 * pos).sin()
            }
        };
        let shaped = match warp_mode {
            WarpMode::Fold => (raw * (1.0 + warp_amt * 2.8)).sin(),
            WarpMode::RingMod => raw * (p * TAU * (1.0 + warp_amt * 3.0)).sin(),
            _ => raw,
        };
        *dst = shaped.clamp(-1.0, 1.0);
    }
}

fn warp_phase(p: f32, mode: WarpMode, amount: f32) -> f32 {
    match mode {
        WarpMode::Sync => (p * (1.0 + amount * 3.5)).fract(),
        WarpMode::Bend => {
            let k = 0.5 + amount * 0.44;
            if p < k {
                0.5 * (p / k.max(0.01))
            } else {
                0.5 + 0.5 * ((p - k) / (1.0 - k).max(0.01))
            }
        }
        WarpMode::FmFromB => (p + amount * 0.32 * (p * TAU * 2.0).sin()).rem_euclid(1.0),
        _ => p,
    }
}

pub(in crate::ui) fn synth_cutoff_hz(tone: f32) -> f32 {
    70. * 250f32.powf(tone.clamp(0., 1.))
}

pub(in crate::ui) fn synth_tone(hz: f32) -> f32 {
    ((hz.clamp(70., 17500.) / 70.).ln() / 250f32.ln()).clamp(0., 1.)
}

pub(in crate::ui) fn sample_filter_response(
    kind: FilterKind,
    cutoff_norm: f32,
    res_norm: f32,
    u: f32,
) -> f32 {
    use crate::ui::components::frequency;
    let q = 0.7 + res_norm.clamp(0.0, 1.0) * 3.2;
    let ratio = frequency::hz(u) / synth_cutoff_hz(cutoff_norm);
    let r2 = ratio * ratio;
    let denom = ((1.0 - r2).powi(2) + (ratio / q).powi(2)).sqrt().max(1e-3);
    let mag = match kind {
        FilterKind::Lp12 => 1.0 / denom,
        FilterKind::Lp24 => {
            let single = 1.0 / denom;
            single * single
        }
        FilterKind::Hp12 => r2 / denom,
        FilterKind::Bp12 => (ratio / q) / denom,
        FilterKind::Notch => (1.0 - r2).abs() / denom,
    };
    frequency::magnitude_y(mag)
}

pub(in crate::ui) fn adsr_nodes(a: f32, d: f32, r: f32) -> (f32, f32, f32) {
    let a_end = (0.04 + a.clamp(0.0, 1.0) * 0.28).clamp(0.04, 0.32);
    let d_end = (a_end + 0.08 + d.clamp(0.0, 1.0) * 0.28).clamp(a_end + 0.08, 0.66);
    let r_start = (0.86 - r.clamp(0.0, 1.0) * 0.14).clamp(d_end + 0.04, 0.92);
    (a_end, d_end, r_start)
}

pub(in crate::ui) fn sample_adsr_curve(a: f32, d: f32, s: f32, r: f32, u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    let (a_end, d_end, r_start) = adsr_nodes(a, d, r);
    let sus = s.clamp(0.0, 1.0);
    if u <= a_end {
        (u / a_end).clamp(0.0, 1.0)
    } else if u <= d_end {
        let f = ((u - a_end) / (d_end - a_end).max(1e-3)).clamp(0.0, 1.0);
        1.0 - (1.0 - sus) * f.powf(0.68)
    } else if u <= r_start {
        sus
    } else {
        let f = ((u - r_start) / (1.0 - r_start).max(1e-3)).clamp(0.0, 1.0);
        sus * (1.0 - f).powi(2)
    }
}

pub(in crate::ui) fn sample_lfo_preview(shape: LfoShape, u: f32) -> f32 {
    let p = u.fract();
    match shape {
        LfoShape::Sine => (p * TAU).sin(),
        LfoShape::Tri => 4.0 * (p - 0.5).abs() - 1.0,
        LfoShape::SawUp => p * 2.0 - 1.0,
        LfoShape::SawDown => 1.0 - p * 2.0,
        LfoShape::Square => {
            if p < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        LfoShape::Random => {
            const STEPS: [f32; 8] = [0.65, -0.45, 0.85, -0.2, 0.35, -0.8, 0.15, -0.55];
            STEPS[((p * 8.0).floor() as usize).min(7)]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cutoff_drag_round_trips_and_clamps_to_oscillator_limits() {
        for tone in [0., 0.25, 0.5, 0.75, 1.] {
            assert!((synth_tone(synth_cutoff_hz(tone)) - tone).abs() < 1e-5);
        }
        assert_eq!(synth_tone(20.), 0.);
        assert_eq!(synth_tone(20000.), 1.);
    }
    #[test]
    fn curves_stay_bounded_across_domain() {
        let mut wave = [0.0_f32; 96];
        sample_wavetable_preview(
            WavetableKind::GrowlBass,
            None,
            0.5,
            WarpMode::Fold,
            0.6,
            &mut wave,
        );
        assert!(
            wave.iter()
                .all(|v| v.is_finite() && (-1.0..=1.0).contains(v))
        );
        for i in 0..=20 {
            let u = i as f32 / 20.0;
            let f = sample_filter_response(FilterKind::Lp24, 0.5, 0.4, u);
            let e = sample_adsr_curve(0.2, 0.4, 0.65, 0.3, u);
            assert!((0.0..=1.0).contains(&f));
            assert!((0.0..=1.0).contains(&e));
        }
    }
}
