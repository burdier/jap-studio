//! Differentiated Liljencrants–Fant flow, normalized to one period.
//! Fit the two exponential constants only when preparing the shared bank.
//! The closure instant is phase-aligned across effort levels for interpolation.
use super::super::{CUSTOM_WT_MIPS, WT_FRAMES, WT_SIZE, build_bandlimited_mips};
use super::MipSelector;
use std::f64::consts::PI;

// One shared bank. Each entry stores the original Catmull-Rom polynomial,
// so per-sample work is just Horner evaluation and the two crossfades.
#[repr(align(64))]
struct Tile([[f32; 4]; 4]);

pub(in crate::audio::synth) struct Pulses {
    // Four corners of the adjacent effort and mip levels in one cache line.
    tiles: Vec<Tile>,
}

impl Tile {
    // Evaluate all four cubic curves together before selecting the crossfade.
    #[inline(never)]
    fn evaluate(&self, t: f32) -> [f32; 4] {
        let [a, b, c, d] = &self.0;
        std::array::from_fn(|i| ((a[i] * t + b[i]) * t + c[i]) * t + d[i])
    }
}

impl Pulses {
    #[inline]
    pub(super) fn sample(&self, sel: MipSelector, phase: f32) -> f32 {
        // Each singer wraps its phase into [0, 1) before lookup.
        let position = phase * WT_SIZE as f32;
        let index = usize::from(position as u16);
        let t = position - index as f32;
        let tile = (sel.m0 * (WT_FRAMES - 1) + sel.f0) * WT_SIZE + (index & (WT_SIZE - 1));
        let v = self.tiles[tile].evaluate(t);
        let effort = |lo: f32, hi: f32| {
            if sel.ff < 0.005 {
                lo
            } else if sel.ff > 0.995 {
                hi
            } else {
                lo + (hi - lo) * sel.ff
            }
        };
        let lo = effort(v[0], v[1]);
        let hi = effort(v[2], v[3]);
        if sel.mf < 0.01 {
            lo
        } else if sel.mf > 0.99 {
            hi
        } else {
            lo + (hi - lo) * sel.mf
        }
    }
}

fn increasing_root(mut lo: f64, mut hi: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..48 {
        let mid = (lo + hi) * 0.5;
        if f(mid) < 0. {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    (lo + hi) * 0.5
}

fn cycle(rd: f64) -> [f32; WT_SIZE] {
    // Fant's Rd parametrization. Tp is the peak flow and Te the main closure.
    let ra = 0.048 * rd - 0.01;
    let rk = 0.224 + 0.118 * rd;
    let rg = 0.25 * rk * (0.5 + 1.2 * rk) / (0.11 * rd - ra * (0.5 + 1.2 * rk));
    let tp = 0.5 / rg;
    let te = tp * (1. + rk);
    let tail = 1. - te;
    let w = PI / tp;
    let (sin_e, cos_e) = (w * te).sin_cos();
    // Continuity at Te and zero integrated flow derivative over a period.
    let eps = increasing_root(0.0001, 1. / ra, |e| e * ra + (-e * tail).exp() - 1.);
    let end = (-eps * tail).exp();
    let area = ((1. - end) / eps - tail * end) / (eps * ra);
    let alpha = increasing_root(-10., 30., |a| {
        let open = -(a * sin_e - w * cos_e + w * (-a * te).exp()) / (sin_e * (a * a + w * w));
        area - open
    });
    std::array::from_fn(|i| {
        let t = (i as f64 / WT_SIZE as f64 + te).fract();
        if t < te {
            (-((t - te) * alpha).exp() * (w * t).sin() / sin_e) as f32
        } else {
            ((end - (-eps * (t - te)).exp()) / (eps * ra)) as f32
        }
    })
}

pub(in crate::audio::synth) fn prepare() -> Box<Pulses> {
    let frames = std::array::from_fn(|i| cycle(2.25 - 1.48 * i as f64 / (WT_FRAMES - 1) as f64));
    let bank = build_bandlimited_mips(&frames);
    let mut tiles = Vec::with_capacity((CUSTOM_WT_MIPS - 1) * (WT_FRAMES - 1) * WT_SIZE);
    for m in 0..CUSTOM_WT_MIPS - 1 {
        for f in 0..WT_FRAMES - 1 {
            for i in 0..WT_SIZE {
                let mut tile = [[0.; 4]; 4];
                for j in 0..4 {
                    let wave = &bank[m + j / 2][f + j % 2];
                    let y0 = wave[(i + WT_SIZE - 1) % WT_SIZE];
                    let y1 = wave[i];
                    let y2 = wave[(i + 1) % WT_SIZE];
                    let y3 = wave[(i + 2) % WT_SIZE];
                    tile[0][j] = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
                    tile[1][j] = y0 - 2.5 * y1 + 2. * y2 - 0.5 * y3;
                    tile[2][j] = -0.5 * y0 + 0.5 * y2;
                    tile[3][j] = y1;
                }
                tiles.push(Tile(tile));
            }
        }
    }
    Box::new(Pulses { tiles })
}

#[cfg(test)]
#[test]
fn closure_stays_aligned_and_flow_returns_to_rest() {
    for i in 0..=32 {
        let wave = cycle(0.77 + 1.48 * i as f64 / 32.);
        assert!((wave[0] + 1.).abs() < 1e-5);
        assert!(wave.iter().all(|v| v.is_finite() && v.abs() <= 1.001));
        assert!(wave.iter().sum::<f32>().abs() / (WT_SIZE as f32) < 0.0002);
    }
}

#[test]
fn pulse_tiles_match_original_cubic_interpolation_bit_for_bit() {
    let frames = std::array::from_fn(|i| cycle(2.25 - 1.48 * i as f64 / (WT_FRAMES - 1) as f64));
    let bank = build_bandlimited_mips(&frames);
    let prepared = prepare();
    for i in 0..12000 {
        let phase = ((i * 997) % 12000) as f32 / 12000.;
        let effort = ((i * 73) % 1100) as f32 / 1000.;
        let hz = 70. * ((i % 601) as f32 / 100.).exp2();
        let sel = MipSelector::new(effort, hz);
        let old = super::super::sample_mip_prepared(&bank, sel, phase);
        assert_eq!(old.to_bits(), prepared.sample(sel, phase).to_bits());
    }
}
