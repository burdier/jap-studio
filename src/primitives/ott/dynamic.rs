//! LR4 only analyzes levels. Two matched shelving sections act on the
//! original stereo pair. At unity the output equals the input at every sample.
use super::{HIGH_CROSSOVER_HZ, LOW_CROSSOVER_HZ, Ott, StereoFrame};
use std::f32::consts::PI;

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Dynamic {
    peak: [f32; 3],
    delta: [f32; 3],
    states: [[f32; 2]; 2],
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-20 { 0. } else { x }
}

/// Bilinear one-pole shelf. Move the pole to keep the midpoint at
/// the crossover while the requested ratio changes.
fn shelf(state: &mut f32, input: f32, gain: f32, coeff: f32, high: bool) -> f32 {
    let v = (input - *state) * coeff;
    let low = *state + v;
    *state = flush(low + v);
    input + (gain - 1.) * if high { input - low } else { low }
}

fn knee(over: f32) -> f32 {
    if over < -3. {
        0.
    } else if over > 3. {
        over
    } else {
        (over + 3.).powi(2) / 12.
    }
}

impl Ott {
    pub(super) fn modern(&mut self, frames: &mut [StereoFrame]) {
        let sr = self.sample_rate;
        let depth = self.depth_pct * 0.01;
        let time = self.time_pct * 0.01;
        let pole = |hz: f32| (PI * (hz / sr).min(0.45)).tan();
        let (lo, hi) = (pole(LOW_CROSSOVER_HZ), pole(HIGH_CROSSOVER_HZ));
        let coeff = |ms: f32| (-1000. / (sr * ms * time)).exp();
        let atk = [18., 9., 4.].map(coeff);
        let rel = [150., 105., 72.].map(coeff);
        let peak_decay = coeff(26.);
        let up = self.upward_pct * 0.01;
        let down = self.downward_pct * 0.01;
        let pre = 10_f32.powf(self.in_gain_db / 20.);
        let mut peak_db = [0f32; 3];
        let mem = &mut self.dynamic;
        for frame in frames {
            let mut mag = [0f32; 3];
            for (ch, x) in frame.iter().enumerate() {
                let (bass, rest) = self.split_lo[ch].split(*x * pre);
                let (mid, high) = self.split_hi[ch].split(rest);
                for (p, v) in mag.iter_mut().zip([bass, mid, high]) {
                    *p = p.max(v.abs());
                }
            }
            // The analysis crossovers lag the direct path. Budget positive
            // gain from the undelayed stereo peak as well, so the first few
            // samples of a hit cannot inherit a quiet note's boost.
            let peak = frame[0].abs().max(frame[1].abs()) * pre;
            let headroom = if peak > 0.125 {
                (-20. * peak.log10() - 1.5).max(0.)
            } else {
                15.
            };
            let mut gain = [1.; 3];
            for b in 0..3 {
                // Peak memory avoids rectifier dips at every zero crossing. Never
                // lift the noise floor, or boost the first loud peak after silence.
                mem.peak[b] = flush(mag[b].max(mem.peak[b] * peak_decay));
                let db = 20. * mem.peak[b].max(1e-5).log10();
                let floor = ((db + 72.) / 15.).clamp(0., 1.);
                let lift =
                    up * floor * (0.72 * knee([-39., -36., -40.][b] - db)).min([10., 13., 15.][b]);
                let cut = down * (0.85 * knee(db - [-19., -18., -22.][b])).min(24.);
                let target = lift - cut;
                let pole = if target < mem.delta[b] {
                    atk[b]
                } else {
                    rel[b]
                };
                mem.delta[b] = flush(target + (mem.delta[b] - target) * pole);
                // A quiet tail can be followed by a new full-scale hit. Do not
                // carry the preceding positive gain into its onset.
                mem.delta[b] = mem.delta[b].min((-db - 18.).max(0.).min(headroom));
                let delta = mem.delta[b] * depth;
                if delta.abs() > peak_db[b].abs() {
                    peak_db[b] = delta;
                }
                let trim = self.in_gain_db + self.out_gain_db + self.band_gains_db[b];
                gain[b] = 10_f32.powf((trim * depth + delta) / 20.);
            }
            let low = gain[0] / gain[1];
            let high = gain[2] / gain[1];
            let a = lo / (lo + low.sqrt());
            let h = hi * high.sqrt();
            let b = h / (1. + h);
            for (x, states) in frame.iter_mut().zip(&mut mem.states) {
                let y = shelf(&mut states[0], *x, low, a, false);
                *x = shelf(&mut states[1], y, high, b, true) * gain[1];
            }
        }
        self.last_band_delta_db = peak_db;
        self.last_activity_db = peak_db
            .into_iter()
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.);
    }
}
