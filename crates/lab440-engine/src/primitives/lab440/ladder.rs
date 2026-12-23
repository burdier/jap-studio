//! BJT ladder core. See R. A. Moog, US3475623A, and D'Angelo & Välimäki,
//! "An improved virtual analog model of the Moog ladder filter", ICASSP 2013,
//! §2. https://doi.org/10.1109/ICASSP.2013.6637744
//! https://patents.google.com/patent/US3475623
//!
//! Four equal capacitors, matched pairs, infinite beta, no Early effect or
//! parasitics. V is the differential voltage across each physical capacitor.
//! With total tail current I, 2 C dV/dt = I [tanh(Vprev/2Vt) - tanh(V/2Vt)].
//! The voltage orientation is chosen for a non-inverting four-stage output.
#[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
mod avx;
#[cfg(test)]
mod oracle;
#[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
mod pairs;
pub mod quad;
use std::f64::consts::{PI, TAU};

pub fn prepare_ladder() {
    #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
    pairs::prepare();
}

const K_OVER_Q: f64 = 8.617_333_262_145e-5; // V/K
const NOMINAL_VT: f64 = 298.15 * K_OVER_Q;
const NOMINAL_C: f64 = 10e-9; // F

#[derive(Clone, Copy, Default)]
pub struct Ladder {
    // Trapezoid history and most recent physical voltages, both in volts.
    history: [f64; 4],
    voltage: [f64; 4],
}

#[derive(Clone, Copy, Default)]
pub struct Bias {
    g: f64,
    thermal: f64,
    input_scale: f64,
    feedback: f64,
}
impl Bias {
    #[inline]
    pub fn new(
        cutoff_hz: f64,
        resonance: f64,
        rate: f64,
        drive: f64,
        capacitance_nf: f64,
        temp_c: f64,
    ) -> Self {
        // Set the bias source at nominal C and temperature. Changing actual C
        // or Vt moves the pole, as it does without a compensation network.
        let vt = K_OVER_Q * (273.15 + temp_c.clamp(-40., 125.));
        let c = capacitance_nf.clamp(0.1, 1000.) * 1e-9;
        let bias = 4. * NOMINAL_C * NOMINAL_VT * TAU * cutoff_hz.max(0.);
        let pole_hz = bias / (4. * c * vt * TAU);
        let g = (PI * (pole_hz / rate.max(1.)).min(0.45)).tan();
        let thermal = 2. * vt;
        // Fixed input divider and output amplifier. Drive changes the input
        // voltage, leaving the real passband loss from feedback intact.
        let input_scale = 0.1 + 0.4 * drive.clamp(0., 1.);
        // Small-signal self-oscillation threshold is k=4, at the pole.
        let feedback = 3.9 * resonance.clamp(0., 1.);
        Self {
            g,
            thermal,
            input_scale,
            feedback,
        }
    }
}

impl Ladder {
    #[cfg(test)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn tick(
        &mut self,
        x: f64,
        cutoff_hz: f64,
        resonance: f64,
        rate: f64,
        drive: f64,
        capacitance_nf: f64,
        temp_c: f64,
    ) -> f64 {
        self.process(
            x,
            Bias::new(cutoff_hz, resonance, rate, drive, capacitance_nf, temp_c),
        )
    }

    pub fn process(&mut self, x: f64, bias: Bias) -> f64 {
        let Bias {
            g,
            thermal,
            input_scale,
            feedback,
        } = bias;
        let input = x * input_scale / thermal;
        let history = self.history.map(|v| v / thermal);
        let mut u = self.voltage.map(|v| v / thermal);
        // Solve all four trapezoid equations simultaneously, including the
        // instantaneous feedback path. Each Newton correction has the form
        // delta[i] = a[i] - b[i]*delta[3]. Forward elimination closes the
        // single loop with one scalar division. No delayed feedback sample.
        // Usually 2–4 steps. Limit a correction to 2Vt per node, keeping
        // headroom for abrupt, simultaneous bias and resonance modulation.
        for _ in 0..12 {
            // Only the four independent transistor pairs can be batched.
            // Keep feedback, Newton corrections and the integrator unchanged.
            #[cfg(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu"))]
            let here = pairs::evaluate(u);
            #[cfg(not(all(target_arch = "x86_64", target_os = "linux", target_env = "gnu")))]
            let here = u.map(f64::tanh);
            let first = (input - feedback * u[3]).tanh();
            let prev = [first, here[0], here[1], here[2]];
            let slope = here.map(|v| g * (1. - v * v));
            let inv = slope.map(|s| 1. / (1. + s));
            let rhs: [f64; 4] =
                std::array::from_fn(|i| history[i] - u[i] + g * (prev[i] - here[i]));
            // Only forward elimination depends on the preceding stage.
            let mut upstream = g * (1. - first * first);
            let mut a = [0.; 4];
            let mut b = [0.; 4];
            let (mut da, mut db) = (0., feedback);
            for i in 0..4 {
                da = (rhs[i] + upstream * da) * inv[i];
                db *= upstream * inv[i];
                a[i] = da;
                b[i] = db;
                upstream = slope[i];
            }
            let last = a[3] / (1. + b[3]);
            let d: [f64; 4] = std::array::from_fn(|i| a[i] - b[i] * last);
            // Compare all four corrections in parallel. The actual
            // maximum is only needed if we limit a Newton step.
            let [x0, x1, x2, x3] = d.map(f64::abs);
            if (x0 > 1.) | (x1 > 1.) | (x2 > 1.) | (x3 > 1.) {
                let norm = d.iter().fold(0_f64, |m, d| m.max(d.abs()));
                let scale = 1. / norm;
                for i in 0..4 {
                    u[i] += d[i] * scale;
                }
            } else {
                for i in 0..4 {
                    u[i] += d[i];
                }
            }
            if !((x0 >= 1e-8) | (x1 >= 1e-8) | (x2 >= 1e-8) | (x3 >= 1e-8)) {
                break;
            }
        }
        for (i, node) in u.iter().enumerate() {
            self.voltage[i] = thermal * node;
            self.history[i] = 2. * self.voltage[i] - self.history[i];
        }
        if !self.voltage[3].is_finite() {
            *self = Self::default();
        }
        10. * self.voltage[3]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain(hz: f64, cutoff: f64, q: f64, rate: f64, c: f64, temp: f64) -> f64 {
        let mut ladder = Ladder::default();
        let w = TAU * hz / rate;
        let n = rate as usize / 5;
        let (mut re, mut im) = (0., 0.);
        for i in 0..n * 2 {
            let (s, co) = (w * i as f64).sin_cos();
            let y = ladder.tick(1e-5 * s, cutoff, q, rate, 0., c, temp);
            if i >= n {
                re += y * co;
                im += y * s;
            }
        }
        2. * re.hypot(im) / (1e-5 * n as f64)
    }

    #[test]
    fn each_stage_is_down_three_db_at_the_pole() {
        for (fs, hz) in [(44100., 1000.), (48000., 14000.), (96000., 20000.)] {
            let measured = gain(hz, hz, 0., fs, 10., 25.);
            assert!((measured - 0.25).abs() < 1e-6, "{fs}: {measured}");
        }
    }

    #[test]
    fn physical_capacitance_and_temperature_change_the_pole_at_fixed_bias() {
        for (c, temp) in [(20., 25.), (5., 25.), (10., 55.)] {
            let cutoff = 1000. * (c / 10.) * ((273.15 + temp) / 298.15);
            let measured = gain(1000., cutoff, 0., 48000., c, temp);
            assert!((measured - 0.25).abs() < 1e-6);
        }
    }

    #[test]
    fn resonance_reduces_bass_and_peaks_at_the_individual_pole() {
        let q = 0.8;
        // Exactly at the pole 4 x 45° makes negative feedback regenerative.
        let resonant = gain(1500., 1500., q, 48000., 10., 25.);
        assert!((resonant - 1. / (4. - 3.9 * q)).abs() < 1e-6);
        let mut ladder = Ladder::default();
        let mut out = 0.;
        for _ in 0..10000 {
            out = ladder.tick(0.23, 1500., q, 48000., 0., 10., 25.);
        }
        assert!((out - 0.23 / (1. + 3.9 * q)).abs() < 1e-8);
    }

    #[test]
    fn extreme_modulation_is_finite_and_silence_recovers() {
        let mut seed = 2468013579_u32;
        let mut random = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f64 / u32::MAX as f64
        };
        for fs in [8000., 44100., 192000.] {
            let mut ladder = Ladder::default();
            for i in 0..32000 {
                let x = if random() > 0.5 { 0.23 } else { -0.23 };
                let c = if i % 2 == 0 { 5. } else { 20. };
                let cutoff = if i < 16000 {
                    fs * 0.45
                } else {
                    20_000. * random()
                };
                let y = ladder.tick(x, cutoff, 1., fs, 1., c, -10. + 90. * random());
                assert!(y.is_finite() && y.abs() < 2., "{fs} {i} {y}");
            }
            for _ in 0..32000 {
                ladder.tick(0., fs * 0.15, 1., fs, 1., 10., 25.);
            }
            assert!(ladder.voltage.iter().all(|v| v.abs() < 1e-9));
        }
    }

    #[test]
    fn alternating_feedback_and_bias_still_satisfy_capacitor_current_balance() {
        let mut ladder = Ladder::default();
        let mut seed = 1771_u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            seed as f64 / u32::MAX as f64
        };
        for _ in 0..10000 {
            let x = if rnd() > 0.5 { 0.23 } else { -0.23 };
            let q = rnd();
            let temp = 5. + 50. * rnd();
            let cutoff = 12000. + 8000. * rnd();
            let prev = ladder.history;
            ladder.tick(x, cutoff, q, 44100., 1., 10., temp);
            let t = 2. * (273.15 + temp) * K_OVER_Q;
            let g = (PI * (cutoff * 298.15 / ((273.15 + temp) * 44100.)).min(0.45)).tan();
            let mut input = 0.5 * x - 3.9 * q * ladder.voltage[3];
            for (v, z) in ladder.voltage.into_iter().zip(prev) {
                let residual = v - z - g * t * ((input / t).tanh() - (v / t).tanh());
                assert!(residual.abs() < 1e-8, "{residual} V");
                input = v;
            }
        }
    }

    #[test]
    fn drive_creates_odd_harmonics_without_even_order_asymmetry() {
        let harmonic = |drive| {
            let mut ladder = Ladder::default();
            let mut bins = [(0_f64, 0_f64); 3];
            for i in 0..4800 {
                let angle = TAU * i as f64 / 48.;
                let y = ladder.tick(0.23 * angle.sin(), 2400., 0.2, 48000., drive, 10., 25.);
                if i >= 2400 {
                    for (j, bin) in bins.iter_mut().enumerate() {
                        let (s, c) = ((j + 1) as f64 * angle).sin_cos();
                        bin.0 += y * s;
                        bin.1 += y * c;
                    }
                }
            }
            bins.map(|(re, im)| re.hypot(im))
        };
        let soft = harmonic(0.);
        let hard = harmonic(1.);
        assert!(hard[1] < hard[0] * 1e-8);
        assert!(hard[2] / hard[0] > 3. * soft[2] / soft[0]);
    }
}
