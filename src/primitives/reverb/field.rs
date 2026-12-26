//! V4. Diffuse the incident wave before it reaches the walls. The output
//! microphones read the arriving wave, the loss filters feed the next pass.
use super::{FDN_CHANNELS, StereoFrame};

const STAGES: usize = 7;
const LEN: usize = 2048;
const PATHS_48K: [[f32; 2]; STAGES] = [
    [13.3, 17.4],
    [31.1, 25.9],
    [52.8, 59.1],
    [88.7, 78.6],
    [137.3, 150.9],
    [211.4, 192.7],
    [321.7, 341.1],
];

pub(super) struct Field {
    lines: Box<[[StereoFrame; STAGES]]>,
    pos: usize,
    valid: usize,
    filters: [[[f32; 2]; 3]; 2],
    pickup: [[f32; 2]; 2],
}

pub(super) struct Diffusion {
    delays: [[usize; 2]; STAGES],
    gain: f32,
    blend: f32,
}

impl Diffusion {
    pub(super) fn new(rate_scale: f32, size_scale: f32, amount: f32) -> Self {
        let scale = rate_scale * (0.65 + 0.35 * size_scale);
        Self {
            delays: PATHS_48K.map(|pair| {
                pair.map(|time| (time * scale).round().clamp(2., (LEN - 1) as f32) as usize)
            }),
            gain: 0.8 * amount.sqrt(),
            blend: (4. * amount).min(1.),
        }
    }
}

// V5 changes only the readout of the room. Keep the decay, feedback
// stability and freeze loop independent of the balance of the two pickups.
pub(super) struct Pickup {
    cut: Cut,
    amount: f32,
}

impl Pickup {
    pub(super) fn new(sr: f32, decay: f32, bass: f32) -> Self {
        // Short rooms and a wide-open sub shelf already carry plenty of bass.
        // Fade in the second pickup over 0.3..2.3 s and 20..120 Hz.
        Self {
            cut: Cut::new(420., sr),
            amount: ((decay - 0.3) * 0.5).clamp(0., 1.) * (2. * bass - 1.),
        }
    }

    pub(super) fn early(&self, gain: f32) -> f32 {
        gain * (1. - 0.30 * self.amount)
    }
}

impl Field {
    pub(super) fn new() -> Self {
        Self {
            lines: vec![[[0.; 2]; STAGES]; LEN].into_boxed_slice(),
            pos: 0,
            valid: 0,
            filters: [[[0.; 2]; 3]; 2],
            pickup: [[0.; 2]; 2],
        }
    }

    pub(super) fn reset(&mut self) {
        self.valid = 0;
        self.filters = [[[0.; 2]; 3]; 2];
        self.clear_pickup();
    }

    pub(super) fn clear_pickup(&mut self) {
        self.pickup = [[0.; 2]; 2];
    }

    pub(super) fn silent(&self) -> bool {
        self.filters == [[[0.; 2]; 3]; 2] && self.pickup == [[0.; 2]; 2]
    }

    #[inline]
    pub(super) fn filter(&mut self, input: StereoFrame, cuts: &[Cut; 3], bass: f32) -> StereoFrame {
        let mut output = input;
        for (signal, state) in output.iter_mut().zip(self.filters.iter_mut()) {
            let [band, low] = cuts[0].tick(*signal, &mut state[0]);
            let high = *signal - std::f32::consts::SQRT_2 * band - low;
            *signal = cuts[1].tick(high, &mut state[1])[1];
            if bass < 1. {
                // A low shelf reduces coherent sub-bass build-up only when
                // the input cut is opened below 120 Hz. Its DC gain is
                // bass² and its high-frequency gain remains one.
                let [band, low] = cuts[2].tick(*signal, &mut state[2]);
                *signal += (bass - 1.) * std::f32::consts::SQRT_2 * band;
                *signal += (bass * bass - 1.) * low;
            } else {
                state[2] = [0.; 2];
            }
        }
        output
    }

    // A second, orthogonal projection of each group of four lines reduces
    // low-frequency cancellations. Above 420 Hz give the later pair more
    // weight, keeping headroom for broadband transients on a wet send.
    #[inline]
    pub(super) fn body(&mut self, t: &[f32; FDN_CHANNELS], p: &Pickup) -> StereoFrame {
        let pair_l = [t[0] + t[2], t[6] - t[4]];
        let pair_r = [t[1] - t[3], t[5] + t[7]];
        let blend = |[a, b]: [f32; 2], sign: f32, state: &mut StereoFrame| {
            let alternate = sign * (a - b);
            let low = p
                .cut
                .tick(0.65 * (0.75 * alternate - 0.20 * (a + b)), state)[1];
            (low + 0.65 * (0.10 * a + 0.30 * b)) * p.amount
        };
        [
            blend(pair_l, 1., &mut self.pickup[0]),
            blend(pair_r, -1., &mut self.pickup[1]),
        ]
    }

    // Each short allpass has unit magnitude. Different left and right path
    // lengths diffuse an impulse without injecting noise or folding to mono.
    #[inline]
    pub(super) fn scatter(
        &mut self,
        input: StereoFrame,
        diffusion: &Diffusion,
        writes: &mut u32,
    ) -> StereoFrame {
        let mut signal = input;
        for (k, path) in diffusion.delays.iter().enumerate() {
            let gain = if k == 1 || k == 4 {
                -diffusion.gain
            } else {
                diffusion.gain
            };
            for ch in 0..2 {
                let delay = path[ch];
                let tap = if self.valid >= delay {
                    self.lines[(self.pos + LEN - delay) % LEN][k][ch]
                } else {
                    0.
                };
                let write = signal[ch] - gain * tap;
                let write = if write.abs() < 1e-24 { 0. } else { write };
                self.lines[self.pos][k][ch] = write;
                *writes |= write.to_bits();
                signal[ch] = tap + gain * write;
            }
        }
        self.valid = (self.valid + 1).min(LEN);
        self.pos = (self.pos + 1) % LEN;
        [
            input[0] + diffusion.blend * (signal[0] - input[0]),
            input[1] + diffusion.blend * (signal[1] - input[1]),
        ]
    }
}

// Two-pole Butterworth cuts keep the -3 dB corner at the knob frequency
// across rates. They are outside the feedback loop and cannot change RT60.
pub(super) struct Cut {
    a: f32,
    b: f32,
    c: f32,
}

impl Cut {
    pub(super) fn new(hz: f32, sr: f32) -> Self {
        let g = (std::f32::consts::PI * (hz / sr).min(0.45)).tan();
        let a = 1. / (1. + g * (g + std::f32::consts::SQRT_2));
        Self {
            a,
            b: g * a,
            c: g * g * a,
        }
    }

    #[inline]
    fn tick(&self, x: f32, state: &mut StereoFrame) -> [f32; 2] {
        let d = x - state[1];
        let band = self.a * state[0] + self.b * d;
        let low = state[1] + self.b * state[0] + self.c * d;
        let clean = |v: f32| if v.abs() > 1e-24 { v } else { 0. };
        state[0] = clean(2. * band - state[0]);
        state[1] = clean(2. * low - state[1]);
        [clean(band), clean(low)]
    }
}

pub(super) struct Losses {
    pub(super) gain: [f32; FDN_CHANNELS],
    pub(super) low_pass: [f32; FDN_CHANNELS],
    pub(super) injection: [f32; FDN_CHANNELS],
}

impl Losses {
    pub(super) fn for_room(
        room: &super::Reverb,
        delays: [usize; FDN_CHANNELS],
        sr: f32,
        decay: f32,
    ) -> Self {
        if room.freeze {
            return Self {
                gain: [1.; FDN_CHANNELS],
                low_pass: [0.; FDN_CHANNELS],
                injection: [0.35; FDN_CHANNELS],
            };
        }
        if room.v4 {
            return Self::new(delays, sr, decay, room.damp_pct * 0.01);
        }
        let gain = delays.map(|d| {
            10.0_f32
                .powf((-3.0 * d as f32) / (decay * sr))
                .clamp(0.0, if room.v3 { 1.0 } else { 0.996 })
        });
        Self {
            gain,
            low_pass: [(room.damp_pct / 100.0).clamp(0.0, 0.92) * 0.72; FDN_CHANNELS],
            injection: [0.35; FDN_CHANNELS],
        }
    }

    // One pole per path. Match the target loss near 6 kHz for this sample
    // rate and travel time, instead of applying a fixed loss on every pass.
    pub(super) fn new(delays: [usize; FDN_CHANNELS], sr: f32, decay: f32, damp: f32) -> Self {
        let frequency = 6000_f32.min(sr * 0.4);
        let k = 2. * (1. - (std::f32::consts::TAU * frequency / sr).cos());
        // A longer bass tail compensates for the faster treble decay.
        // The 0.475 slope is calibrated to broadband T20 at the default
        // cuts and 40% damping, measured from 44.1 through 192 kHz.
        let scale = -3. * std::f32::consts::LN_10 / (sr * decay * (1. + 0.475 * damp));
        let gain = delays.map(|length| (scale * length as f32).exp());
        let low_pass = delays.map(|length| {
            let b = (-4. * damp * scale * length as f32).min(12.).exp_m1();
            2. * b / (2. * b + k + (k * (k + 4. * b)).sqrt())
        });
        // Normalize the energy of each geometric echo train. This keeps
        // long decays from increasing the entire late field indefinitely.
        // Short rooms lose energy before the first FDN tap too. Apply
        // only the additional first-trip loss below the calibrated 2.4 s.
        let first = -3. * std::f32::consts::LN_10 * (1. / decay - 1. / 2.4).max(0.) / sr;
        let injection = std::array::from_fn(|i| {
            0.7 * (1. - gain[i] * gain[i]).sqrt() * (first * delays[i] as f32).exp()
        });
        Self {
            gain,
            low_pass,
            injection,
        }
    }
}
