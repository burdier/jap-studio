//! Extra circuit elements. Each voice owns its capacitor voltages and noise
//! generator. Electrical state is independent of the DAW block size.
use super::{Expression, LabPatch};
use std::f64::consts::{LN_2, TAU};

const BOLTZMANN: f64 = 1.380649e-23;
const K_OVER_Q: f64 = 8.617333262145e-5;

#[derive(Clone, Copy, Default)]
pub(super) struct Modules {
    rate: f64,
    pub(super) osc: super::lfo::Lfo,
    mod_cap: f64,
    decaying: bool,
    noise_seed: u32,
    noise_cap: f64,
    noise_rate: f64,
    saturation_in: f64,
    ring_dc: f64,
    coupling_rate: f64,
    pressure: f32,
    slide: f32,
    gate: f64,
}

impl Modules {
    #[cfg(test)]
    pub(super) fn new(note: u8, rate: f64) -> Self {
        Self::with_card(note, rate, 0)
    }
    pub(super) fn with_card(note: u8, rate: f64, id: u32) -> Self {
        Self {
            rate,
            osc: super::lfo::Lfo::new(rate, id),
            noise_seed: 0xd1f49141 ^ (u32::from(note) + 1).wrapping_mul(0x9e3779b9),
            // Finite bandwidth at the preamp and interstage AC coupling.
            noise_rate: -(-TAU * 12000. / rate).exp_m1(),
            coupling_rate: -(-TAU * 10. / rate).exp_m1(),
            gate: 1.,
            ..Self::default()
        }
    }

    pub(super) fn expression(&mut self, mut e: Expression, smoothing: f32) -> Expression {
        self.pressure += smoothing * (e.pressure - self.pressure);
        self.slide += smoothing * (e.slide - self.slide);
        e.pressure = self.pressure;
        e.slide = self.slide;
        e
    }

    // Paths that bypass the envelope still need a finite note lifetime.
    pub(super) fn gate(&mut self, released: bool, release: f32) -> f64 {
        if released {
            self.gate *= (-1. / (self.rate * release.max(0.01) as f64)).exp();
        }
        self.gate
    }

    pub(super) fn lfo(&mut self, p: &LabPatch, cv: f32) -> f32 {
        self.osc.tick(p, cv)
    }

    pub(super) fn mod_env(&mut self, p: &LabPatch, released: bool) -> f32 {
        // A 2 V source charges C to the 1 V comparator threshold, then the
        // discharge resistor is switched from the supply to the sustain rail.
        let (target, time) = if released {
            (0., p.mod_release as f64)
        } else if self.decaying {
            (p.mod_sustain as f64, p.mod_decay as f64)
        } else {
            (2., p.mod_attack as f64 / LN_2)
        };
        self.mod_cap += (target - self.mod_cap) * -(-1. / (self.rate * time.max(1e-5))).exp_m1();
        if self.mod_cap >= 1. - 1e-12 {
            self.mod_cap = 1.;
            self.decaying = true;
        }
        self.mod_cap as f32
    }

    pub(super) fn noise(&mut self, p: &LabPatch) -> f32 {
        // 100 kΩ resistor integrated to Nyquist, followed by the preamp.
        // A uniform bipolar source scaled by sqrt(3) has unit variance.
        let mut seed = self.noise_seed;
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        self.noise_seed = seed;
        let thermal = 4. * BOLTZMANN * (p.temperature as f64 + 273.15) * 100000.;
        let v =
            (f64::from(seed) * (2. / u32::MAX as f64) - 1.) * (1.5 * thermal * self.rate).sqrt();
        self.noise_cap += self.noise_rate * (v - self.noise_cap);
        (self.noise_cap * 40_000.) as f32 * p.noise_level
    }

    pub(super) fn drive(&mut self, p: &LabPatch, x: f32, cv: f32) -> f32 {
        // Differential BJT pair. The average of tanh over the segment between
        // consecutive input voltages suppresses aliasing near the rails.
        let thermal = 2. * K_OVER_Q * (273.15 + p.temperature as f64);
        let depth = (p.saturation + cv).clamp(0., 1.) as f64;
        let k = (0.08 + 1.1 * depth) / thermal;
        let u = k * self.saturation_in;
        let v = k * f64::from(x);
        self.saturation_in = f64::from(x);
        let log_cosh = |t: f64| t.abs() + (-2. * t.abs()).exp().ln_1p();
        let current = if (v - u).abs() < 1e-6 {
            ((u + v) * 0.5).tanh()
        } else {
            (log_cosh(v) - log_cosh(u)) / (v - u)
        };
        let wet = 0.45 * current / (0.45 * k).tanh();
        x + depth as f32 * (wet as f32 - x)
    }

    pub(super) fn ring(&mut self, p: &LabPatch, a: f32, b: f32) -> f32 {
        // Double-balanced multiplier built from matched differential pairs.
        // An AC coupling capacitor blocks the DC product of equal pitches.
        let k = 0.16 / (2. * K_OVER_Q * (273.15 + p.temperature as f64));
        let x = 0.52 * (k * f64::from(a)).tanh() * (k * f64::from(b)).tanh();
        self.ring_dc += self.coupling_rate * (x - self.ring_dc);
        (x - self.ring_dc) as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lab440_schmitt_rate_and_rc_envelope_independent_of_host() {
        for rate in [8000., 44100., 96000.] {
            let p = LabPatch {
                lfo_rate: 5.,
                lfo_shape: 0.,
                mod_attack: 0.01,
                mod_sustain: 0.4,
                mod_decay: 0.02,
                mod_release: 0.02,
                ..LabPatch::default()
            };
            let mut m = Modules::new(60, rate);
            let mut prev = 0.;
            let mut rises = 0;
            for _ in 0..(rate * 0.99) as usize {
                let next = m.lfo(&p, 0.);
                rises += u32::from(next > 0. && prev <= 0.);
                assert!(next.abs() <= 1.);
                prev = next;
            }
            assert_eq!(rises, 5);
            for _ in 0..(rate * 0.01) as usize {
                m.mod_env(&p, false);
            }
            assert!((m.mod_cap - 1.).abs() < 0.002);
            for _ in 0..(rate * 0.02) as usize {
                m.mod_env(&p, false);
            }
            assert!((m.mod_cap - 0.4 - 0.6 / std::f64::consts::E).abs() < 0.002);
            let peak = m.mod_cap;
            for _ in 0..(rate * 0.02) as usize {
                m.mod_env(&p, true);
            }
            assert!((m.mod_cap - peak / std::f64::consts::E).abs() < 0.002);
        }
    }

    #[test]
    fn lab440_ring_sidebands_and_temperature_dependence() {
        let mut m = Modules::new(60, 48000.);
        let p = LabPatch {
            noise_level: 1.,
            saturation: 1.,
            ..LabPatch::default()
        };
        let mut bins = [0.; 4];
        for i in 0..4800 {
            let angle = TAU * i as f64 / 48000.;
            let y = m.ring(
                &p,
                (0.2 * (400. * angle).sin()) as f32,
                (0.2 * (1000. * angle).sin()) as f32,
            );
            for (slot, hz) in bins.iter_mut().zip([400., 600., 1000., 1400.]) {
                *slot += y as f64 * (angle * hz).cos();
            }
        }
        assert!(bins[1].abs() > 100. && bins[3].abs() > 100.);
        assert!(bins[0].abs() < 1. && bins[2].abs() < 1.);
        let mut warm = m;
        let hot = LabPatch {
            temperature: 55.,
            ..p
        };
        assert!(warm.noise(&hot).abs() > m.noise(&p).abs());
        assert!(warm.drive(&hot, 0.1, 0.).abs() < m.drive(&p, 0.1, 0.).abs());
    }
}
