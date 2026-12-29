//! Voice-card offsets repeat every eight triggers. The capacitor initial
//! conditions also depend on the trigger count, so an offline take is repeatable.
//! Amounts are design choices, not measured tolerances of a particular unit.
use super::LabPatch;
use crate::devices::lab440::variation as var;

#[inline]
pub(super) fn soft_pair(a: f64, b: f64) -> f64 {
    (a + b) / ((1. + a * a).sqrt() + (1. + b * b).sqrt())
}

fn hash(mut k: u32) -> f64 {
    k = (k ^ (k >> 16)).wrapping_mul(0x7feb352d);
    k = (k ^ (k >> 15)).wrapping_mul(0x846ca68b);
    f64::from(k ^ (k >> 16)) / f64::from(u32::MAX) * 2. - 1.
}

#[derive(Clone, Copy, Default)]
pub struct Character {
    pub phase: [f64; 4],
    pub pitch: [f64; 4],
    pub time_scale: f64,
    pub filter: f32,
    pub gain: f64,
    trim: [f64; 4],
    drift: [f64; 4],
    filter_trim: f64,
    filter_seed: u32,
    filter_walk: f64,
    filter_motion: f64,
    amp_trim: f64,
    speed_trim: f64,
    seed: u32,
    wait: u32,
    step: u32,
    slew: f64,
    last: f64,
    push: f64,
    sag: f64,
    sag_rate: f64,
    dc: f64,
    dc_rate: f64,
}

impl Character {
    pub fn new(sr: f64, id: u32, patch: &LabPatch) -> Self {
        let card = (id % 32 + 1).wrapping_mul(0xb5297a4d);
        let seed = id.wrapping_add(1).wrapping_mul(0x68e31da4);
        let v = f64::from(patch.variation_amount(var::PHASE));
        let mut c = Self {
            // A shared starting offset keeps the low end intact. Smaller
            // independent offsets prevent stacked attacks from phase-locking.
            phase: std::array::from_fn(|i| {
                (v * (0.28 * hash(seed ^ 11) + 0.12 * hash(seed ^ (17 + i as u32)))).rem_euclid(1.)
            }),
            trim: std::array::from_fn(|i| hash(card ^ (2 + i as u32))),
            filter_trim: hash(card ^ 6),
            filter_seed: seed ^ 0x95d412df,
            speed_trim: hash(card ^ 7),
            amp_trim: hash(card ^ 8),
            seed,
            step: (sr * 0.005).round() as u32,
            slew: -(-1. / (0.005 * sr)).exp_m1(),
            sag_rate: -(-1. / (0.042 * sr)).exp_m1(),
            dc_rate: -(-std::f64::consts::TAU * 5. / sr).exp_m1(),
            push: patch.push as f64,
            ..Self::default()
        };
        c.update(patch);
        c
    }
    pub fn update(&mut self, p: &LabPatch) {
        if self.wait != 0 {
            self.wait -= 1;
            return;
        }
        self.wait = self.step - 1;
        // Independent, mean-reverting excursions. The fixed 5 ms control
        // interval keeps the time distribution independent of the host block.
        let amount = |id| f64::from(p.variation_amount(id));
        let spread = amount(var::PITCH_SPREAD);
        let drift = amount(var::PITCH_DRIFT);
        for i in 0..4 {
            self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let drive = f64::from(self.seed) / 2147483648. - 1.;
            self.drift[i] = (self.drift[i] * 0.993 + 0.16 * drive).clamp(-1.8, 1.8);
            // Retain the original operation order when splitting a linked patch.
            let cents = if spread == drift {
                spread * (2.35 * self.trim[i] + self.drift[i])
            } else {
                spread * 2.35 * self.trim[i] + drift * self.drift[i]
            };
            self.pitch[i] = (cents / 1200.).exp2();
        }
        self.time_scale = 1. + amount(var::TIMING) * 0.086 * self.speed_trim;
        // A separate, bounded, mean-reverting control voltage. The second
        // pole smooths the random steps over ~60 ms before the VCF slew.
        // Never draw from the oscillator random stream or modulate pitch.
        let depth = amount(var::FILTER_DRIFT);
        if depth > 0. || self.filter_motion != 0. {
            self.filter_seed = self
                .filter_seed
                .wrapping_mul(1664525)
                .wrapping_add(1013904223);
            let noise = f64::from(self.filter_seed) / 2147483648. - 1.;
            self.filter_walk = (0.984 * self.filter_walk + 0.10 * noise).clamp(-1., 1.);
            self.filter_motion += 0.08 * (depth * self.filter_walk - self.filter_motion);
            if depth == 0. && self.filter_motion.abs() < 1e-7 {
                self.filter_motion = 0.;
            }
        }
        let offset = amount(var::FILTER_SPREAD) * 0.145 * self.filter_trim;
        self.filter = (offset + 0.55 * self.filter_motion).exp2() as f32;
        self.gain = 1. + amount(var::LEVEL) * 0.065 * self.amp_trim;
    }

    pub fn mix(&mut self, x: f64, p: &LabPatch) -> f64 {
        let depth = p.push as f64;
        self.push += self.slew * (depth - self.push);
        let k = self.push;
        if k < 1e-7 {
            self.last = x;
            self.dc = 0.;
            self.sag = 0.;
            return x;
        }
        let bias = 0.23 * k;
        self.driven(x, k, bias, bias / (1. + bias * bias).sqrt())
    }

    #[inline(always)]
    fn driven(&mut self, x: f64, k: f64, bias: f64, offset: f64) -> f64 {
        // Biased, soft current limit. The divided difference of sqrt(1+x²)
        // is (x0+x1)/(sqrt(1+x0²)+sqrt(1+x1²)), including equal inputs.
        // This integrates the stage between samples without a small denominator.
        self.sag += self.sag_rate * (x.abs() - self.sag);
        let drive = (1. + 9. * k) / (1. + k * self.sag * 0.72);
        let a = drive * x + bias;
        let b = drive * self.last + bias;
        self.last = x;
        let wet = soft_pair(a, b) - offset;
        self.dc += self.dc_rate * (wet - self.dc);
        let colored = (wet - self.dc) * (1. + (0.29 * drive).powi(2)).sqrt() / drive;
        x + k * (colored - x)
    }

    // At a steady control setting the bias is shared, but each voice keeps
    // independent supply sag, DC blocker and previous-sample history.
    #[inline(always)]
    pub fn mix_group<const N: usize>(
        lanes: [&mut Character; N],
        x: [f32; N],
        p: &LabPatch,
    ) -> [f32; N] {
        let k = f64::from(p.push);
        if k < 1e-7 || lanes.iter().any(|v| v.push != k) {
            return std::array::from_fn(|i| lanes[i].mix(f64::from(x[i]), p) as f32);
        }
        let bias = 0.23 * k;
        let offset = bias / (1. + bias * bias).sqrt();
        std::array::from_fn(|i| lanes[i].driven(f64::from(x[i]), k, bias, offset) as f32)
    }
}

#[cfg(test)]
mod tests {
    use crate::devices::lab440 as lab;
    #[test]
    fn lab440_filter_motion_leaves_the_oscillators_alone() {
        use super::{Character, LabPatch, var};
        let mut params = lab::preset(lab::MEDIANOCHE);
        var::stable_sub(&mut params.lab);
        let still = LabPatch::from_params(&params);
        params.set_param(var::FILTER_DRIFT, 1.);
        let moving = LabPatch::from_params(&params);
        for sr in [44100., 48000., 96000.] {
            let mut a = Character::new(sr, 12, &still);
            let mut b = Character::new(sr, 12, &moving);
            let mut delta = 0f32;
            for _ in 0..sr as usize {
                a.update(&still);
                b.update(&moving);
                assert_eq!(a.pitch, b.pitch);
                assert_eq!(b.pitch, [1.; 4]);
                assert_eq!(a.phase, b.phase);
                assert_eq!((a.gain, a.time_scale), (b.gain, b.time_scale));
                delta = delta.max((b.filter - a.filter).abs());
            }
            assert!(delta > 0.02);
        }
    }
    #[test]
    fn paired_mix_matches_scalar_during_push_automation() {
        use super::{Character, LabPatch};
        let mut patch = LabPatch {
            push: 0.055,
            ..LabPatch::default()
        };
        let mut voices: [Character; 4] =
            std::array::from_fn(|i| Character::new(48000., i as u32, &patch));
        let mut reference = voices;
        for n in 0..4096 {
            if n == 512 {
                patch.push = 0.;
            }
            if n == 2048 {
                patch.push = 0.83;
            }
            let input = std::array::from_fn(|i| (n as f32 * 0.036 * (i + 1) as f32).sin());
            let got = Character::mix_group(voices.each_mut(), input, &patch);
            for i in 0..4 {
                let expected = reference[i].mix(f64::from(input[i]), &patch) as f32;
                assert_eq!(got[i].to_bits(), expected.to_bits());
                assert_eq!(voices[i].sag.to_bits(), reference[i].sag.to_bits());
                assert_eq!(voices[i].dc.to_bits(), reference[i].dc.to_bits());
            }
        }
    }
}
