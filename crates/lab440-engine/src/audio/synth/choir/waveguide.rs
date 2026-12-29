//! Power-normalized travelling waves. Each segment's two flight times
//! are folded into its return delay, omitting the common output latency.
//! Eight oral segments plus a five-segment side branch at the velum.
use crate::devices::synth::choir::interpolate_vowels;

// Design areas in cm², glottis to lips, in VOWELS order. Fitted to the
// first four neutral resonances of a 17 cm lossless tube, not anatomical scans.
const PROFILES: [[f32; 8]; 7] = [
    [0.867, 0.883, 3.279, 0.663, 0.483, 1.472, 5.274, 0.242],
    [0.948, 0.858, 2.016, 0.483, 2.203, 7.088, 5.588, 0.947],
    [0.683, 0.75, 0.578, 0.827, 2.991, 4.65, 7.672, 3.35],
    [0.695, 1.69, 3.417, 3.353, 2.261, 1.124, 2.039, 2.724],
    [0.556, 1.846, 3.861, 4.571, 1.895, 0.437, 0.316, 1.516],
    [0.859, 1.208, 2.429, 2.665, 2.46, 0.781, 2.664, 0.666],
    [0.631, 1.162, 1.456, 1.558, 2.068, 1.841, 4.231, 4.369],
];

pub(super) fn profile(front: f32, open: f32) -> [f32; 8] {
    interpolate_vowels(front, open, |i| PROFILES[i])
}

#[derive(Default, Clone, Copy)]
struct Row([f32; 13]);

impl Row {
    #[inline(always)]
    fn interpolate(&self, previous: &Self, t: f32) -> Self {
        Self(std::array::from_fn(|i| {
            0.984 * (self.0[i] + t * (previous.0[i] - self.0[i]))
        }))
    }
}

#[derive(Default)]
pub(super) struct Guide {
    history: [Row; 32],
    cursor: usize,
    delay: f32,
    target: f32,
    radiation: [f32; 2],
    pole: f32,
    areas: [f32; 13],
    reflection: [f32; 12],
    transmission: [f32; 12],
    velum: [f32; 3],
}

impl Guide {
    pub(super) fn suspend(&mut self) {
        self.delay = 0.;
    }

    pub(super) fn tune(
        &mut self,
        mut oral: [f32; 8],
        nasal: f32,
        rate: f32,
        scale: f32,
        s: &super::Singer,
    ) {
        oral[2] *= 1. - 1.6 * s.target.open;
        oral[4] *= 1. + 2. * s.target.front;
        oral[5] *= 1. - 2. * s.target.front;
        oral[7] *= 1. + 3. * s.target.open;
        let mut a = [0.; 13];
        a[..8].copy_from_slice(&oral);
        a[8..].copy_from_slice(&[1.5 * nasal * nasal, 1.55, 2.45, 2.1, 0.95]);
        let length = 0.17 / (scale * (1. + 0.035 * s.identity));
        self.target = (2. * length * rate / (343. * 8.)).clamp(1., 31.);
        if self.delay == 0. {
            self.history.fill(Row::default());
            self.radiation = [0.; 2];
            self.pole = 1. - (-std::f32::consts::TAU * 6800. / rate).exp();
            self.areas = a;
            self.delay = self.target;
        } else {
            for (area, goal) in self.areas.iter_mut().zip(a) {
                *area += (goal - *area) * s.response;
            }
        }
        let a = &self.areas;
        for (i, pair) in a.windows(2).enumerate() {
            let (l, r) = (pair[0], pair[1]);
            self.reflection[i] = (l - r) / (l + r);
            self.transmission[i] = 2. * (l * r).sqrt() / (l + r);
        }
        let sum = a[3] + a[4] + a[8];
        self.velum = [a[3], a[4], a[8]].map(|v| (v / sum).sqrt());
    }

    // Keep the independent return pass separate for packed loads and
    // stores. Slots 3 and 7 are replaced by the velum and lip boundaries.
    #[inline(never)]
    fn reflect(
        row: &mut [f32; 13],
        r: &[f32; 12],
        t: &[f32; 12],
        forward: &[f32; 13],
        back: &[f32; 13],
    ) {
        for i in 0..12 {
            row[i] = r[i] * forward[i] + t[i] * back[i + 1];
        }
    }

    #[inline(never)]
    pub(super) fn process(&mut self, x: f32, slew: f32) -> f32 {
        // A newly enabled singer may be waiting for the next control tick.
        if self.delay == 0. {
            return 0.;
        }
        self.delay += (self.target - self.delay) * slew;
        let n = usize::from(self.delay as u16);
        let t = self.delay - n as f32;
        let head = self.cursor.wrapping_sub(n) & 31;
        let recent = &self.history[head];
        let older = &self.history[head.wrapping_sub(1) & 31];
        let back = recent.interpolate(older, t).0;
        let row = &mut self.history[self.cursor].0;
        self.cursor = (self.cursor + 1) & 31;
        // Separate forward propagation from the reflected waves. The
        // return updates are independent and can be evaluated together.
        let r = &self.reflection;
        let t = &self.transmission;
        let mut forward = [0.; 13];
        forward[0] = x + 0.74 * back[0];
        for i in 0..3 {
            forward[i + 1] = t[i] * forward[i] - r[i] * back[i + 1];
        }
        let [a, b, c] = self.velum;
        let p = 2. * (a * forward[3] + b * back[4] + c * back[8]);
        forward[4] = p * b - back[4];
        forward[8] = p * c - back[8];
        for i in 4..7 {
            forward[i + 1] = t[i] * forward[i] - r[i] * back[i + 1];
        }
        for i in 8..12 {
            forward[i + 1] = t[i] * forward[i] - r[i] * back[i + 1];
        }
        Self::reflect(row, r, t, &forward, &back);
        let mouth = forward[7];
        let nose = forward[12];
        row[3] = p * a - forward[3];
        row[7] = -0.79 * mouth;
        row[12] = -0.71 * nose;
        // The short tube repeats its resonance pattern above the eighth
        // mode. Roll off those images before mixing with the dry formants.
        let mut out = 0.32 * (mouth + 0.52 * nose);
        for z in &mut self.radiation {
            *z += self.pole * (out - *z);
            out = *z;
        }
        out
    }
}
