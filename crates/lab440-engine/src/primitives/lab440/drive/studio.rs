//! Process only the difference relative to a matched, delayed dry signal.
//! Unity stays exact even at Nyquist, where a half-band filter rolls off.
use super::{cell::flush, output::Output};
use crate::audio::synth::HalfBand;
pub const LATENCY: usize = 47;

#[derive(Default, Clone, Copy, PartialEq)]
struct Channel {
    base: HalfBand,
    inner: HalfBand,
    prior: f64,
    output: Output,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Oversample {
    channels: [Channel; 2],
    delay: [[f32; 2]; LATENCY],
    cv: [f64; 17],
    head: usize,
    key_head: usize,
}
impl Default for Oversample {
    fn default() -> Self {
        Self {
            channels: [Channel::default(); 2],
            delay: [[0.; 2]; LATENCY],
            cv: [0.; 17],
            head: 0,
            key_head: 0,
        }
    }
}
impl Oversample {
    #[inline]
    pub fn up(&mut self, input: [f32; 2], cv: f64) -> ([[f64; 2]; 4], f64) {
        let mut out = [[0.; 2]; 4];
        for (i, ch) in self.channels.iter_mut().enumerate() {
            let [a, b] = ch.base.up(f64::from(input[i]));
            [out[0][i], out[1][i]] = ch.inner.up(a);
            [out[2][i], out[3][i]] = ch.inner.up(b);
        }
        let key = std::mem::replace(&mut self.cv[self.key_head], cv);
        self.key_head = (self.key_head + 1) % 17;
        (out, key)
    }
    #[inline]
    pub fn down(&mut self, input: [f32; 2], four: [[f64; 2]; 4], reference: f64) -> [f32; 2] {
        // Interpolation reaches its center at 17.25 host samples. Apply
        // that phase's solo crossfade to the corresponding delayed dry frame.
        if reference != 1. {
            let at = (self.head + LATENCY - self.cv.len()) % LATENCY;
            for v in &mut self.delay[at] {
                *v *= reference as f32;
            }
        }
        let mut out = std::mem::replace(&mut self.delay[self.head], input);
        self.head = (self.head + 1) % LATENCY;
        for (i, ch) in self.channels.iter_mut().enumerate() {
            // 11.5 frames up + (22.5 + 0.5) / 2 on the inner pair + 24 down.
            // Select the inner phase to land on an integer host frame.
            let a = ch.inner.down(ch.prior, four[0][i]);
            let b = ch.inner.down(four[1][i], four[2][i]);
            ch.prior = four[3][i];
            out[i] = (out[i] as f64 + ch.output.down(a, b)) as f32;
        }
        out
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Front {
    peak: f64,
    body: f64,
    release: f64,
    rise: f64,
    fall: f64,
}
impl Front {
    pub fn new(rate: f64) -> Self {
        let coef = |ms: f64| -(-1000. / (rate * ms)).exp_m1();
        Self {
            peak: 0.,
            body: 0.,
            release: coef(4.),
            rise: coef(11.),
            fall: coef(52.),
        }
    }
    pub fn quiet(&self) -> bool {
        self.peak == 0. && self.body == 0.
    }
    // The gap between peak and body briefly backs off the drive on both channels.
    pub fn attack(&mut self, x: [f64; 2]) -> f64 {
        let a = x[0].abs().max(x[1].abs());
        self.peak = flush(a.max(self.peak + self.release * (a - self.peak)));
        let g = if self.peak > self.body {
            self.rise
        } else {
            self.fall
        };
        self.body = flush(self.body + g * (self.peak - self.body));
        let t = ((self.peak - 1.32 * self.body) / (self.peak + 1e-6)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}
