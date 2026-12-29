//! Per-singer resonances and a nasal pole/zero approximation. All poles
//! interpolate inside the unit disk, including across abrupt XY changes.
use std::f32::consts::{PI, TAU};

// Store like coefficients together so independent resonances can run
// in parallel. Accumulate their outputs in the original frequency order.
#[derive(Clone, Copy)]
struct Bands<const N: usize> {
    re: [f32; N],
    im: [f32; N],
    cos: [f32; N],
    sin: [f32; N],
    target_cos: [f32; N],
    target_sin: [f32; N],
    gain: [f32; N],
}

impl<const N: usize> Default for Bands<N> {
    fn default() -> Self {
        Self {
            re: [0.; N],
            im: [0.; N],
            cos: [0.; N],
            sin: [0.; N],
            target_cos: [0.; N],
            target_sin: [0.; N],
            gain: [0.; N],
        }
    }
}

// Bandwidths are fixed for the entire section, including linked notes.
pub(super) fn radii(sr: f32) -> [f32; 7] {
    [92., 112., 155., 208., 255., 78., 185.].map(|bw| (-PI * bw / sr).exp())
}

impl<const N: usize> Bands<N> {
    fn tune(&mut self, i: usize, hz: f32, radius: f32, sr: f32) {
        let (sin, cos) = (TAU * (hz / sr).min(0.435)).sin_cos();
        self.target_cos[i] = radius * cos;
        self.target_sin[i] = radius * sin;
        if self.gain[i] == 0. {
            self.cos[i] = self.target_cos[i];
            self.sin[i] = self.target_sin[i];
        }
        self.gain[i] = 2. * (1. - radius);
    }

    #[inline]
    fn process(&mut self, x: f32, slew: f32) -> [f32; N] {
        for i in 0..N {
            self.cos[i] += slew * (self.target_cos[i] - self.cos[i]);
            self.sin[i] += slew * (self.target_sin[i] - self.sin[i]);
            let re = self.re[i] * self.cos[i] - self.im[i] * self.sin[i] + self.gain[i] * x;
            self.im[i] = self.re[i] * self.sin[i] + self.im[i] * self.cos[i];
            self.re[i] = re;
        }
        self.re
    }
}

#[derive(Default, Clone, Copy)]
pub(super) struct Tract {
    mouth: Bands<4>,
    upper_and_nose: Bands<2>,
    notch: Bands<1>,
}

impl Tract {
    pub(super) fn ready(&self) -> bool {
        self.notch.gain[0] > 0.
    }
    pub(super) fn tune(
        &mut self,
        hz: [f32; 5],
        scale: f32,
        identity: f32,
        pitch: f32,
        sr: f32,
        radii: &[f32; 7],
    ) {
        // F1 follows the fundamental when a high voice opens up to sing a
        // closed vowel. Keep the upper formants distinct across singers.
        let first = hz[0] * scale * (1. + identity * 0.019);
        let lift = ((pitch - 0.82 * first) / (0.26 * first)).clamp(0., 1.);
        let first = first + lift * (pitch * 1.05 - first).clamp(0., 370.);
        let freqs = [
            first,
            (hz[1] * scale * (1. + identity * 0.026)).max(first + 115.),
            hz[2] * scale * (1. + identity * 0.064),
            hz[3] * scale * (1. + identity * 0.052),
            hz[4] * scale * (1. + identity * 0.048),
        ];
        for i in 0..4 {
            self.mouth.tune(i, freqs[i], radii[i], sr);
        }
        self.upper_and_nose.tune(0, freqs[4], radii[4], sr);
        self.upper_and_nose.tune(1, 265. * scale, radii[5], sr);
        self.notch.tune(0, 670. * scale, radii[6], sr);
    }

    #[inline(never)]
    pub(super) fn process(&mut self, x: f32, nasal: f32, slew: f32) -> f32 {
        let [a, b, c, d] = self.mouth.process(x, slew);
        let [e, nose] = self.upper_and_nose.process(x, slew);
        let oral = 0.018 * x + a + 0.76 * b + 0.78 * c + 0.44 * d + 0.21 * e;
        let [null] = self.notch.process(oral, slew);
        oral + nasal * (0.65 * nose - 0.50 * null - 0.26 * oral)
    }
}
