//! OTA-C state-variable band-pass. Topology inspired by the LM13700
//! datasheet, Fig. 32 (https://www.ti.com/lit/ds/symlink/lm13700.pdf).
//! The summers are ideal, each matched differential input pair limits its
//! current to I_bias. This is our circuit, not a recovered SE-1 schematic.
use crate::devices::lab440::FilterParams;

#[derive(Clone, Copy, Default)]
pub(super) struct Bandpass {
    band: f64,
    low: f64,
}

impl Bandpass {
    pub(super) fn tick(
        &mut self,
        x: f64,
        cutoff: f64,
        resonance: f64,
        rate: f64,
        patch: &FilterParams,
    ) -> f64 {
        // C dv/dt = I_bias tanh(v_in / 2Vt). At 25 C and 10 nF the
        // small-signal transconductance I_bias / 2Vt sets the requested pole.
        let kelvin = 273.15 + patch.temperature as f64;
        let thermal = 2. * 8.617333262145e-5 * kelvin;
        let ratio = 298.15 / kelvin * 10. / patch.filter_cap as f64;
        let g = (std::f64::consts::PI * (cutoff * ratio / rate).clamp(0., 0.45)).tan();
        let k = 2. - 1.96 * resonance.clamp(0., 1.);
        let scale = (0.008 + 0.12 * patch.drive as f64) / thermal;
        let input = x * scale;
        let ub = self.band / thermal;
        let ul = self.low / thermal;
        // Substitute low = ul + g*tanh(b) into the first trapezoid equation.
        // The residual increases strictly and the OTA limits b to ub ± g.
        let (mut lo, mut hi) = (ub - g, ub + g);
        let mut b = ((ub + g * (input - ul)) / (1. + g * (k + g))).clamp(lo, hi);
        for _ in 0..12 {
            let j = b.tanh();
            let h = (input - k * b - ul - g * j).tanh();
            let residual = b - ub - g * h;
            let db = residual / (1. + g * (1. - h * h) * (k + g * (1. - j * j)));
            if db.abs() < 1e-9 {
                b -= db;
                break;
            }
            if residual > 0. {
                hi = b;
            } else {
                lo = b;
            }
            let next = b - db;
            b = if next >= lo && next <= hi {
                next
            } else {
                (lo + hi) * 0.5
            };
        }
        let l = ul + g * b.tanh();
        self.band = (2. * b - ub) * thermal;
        self.low = (2. * l - ul) * thermal;
        b / scale * 0.48
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_bandpass_rejects_bass_and_treble_and_tracks_capacitance() {
        let gain = |hz: f64, cap: f32| {
            let mut ota = Bandpass::default();
            let p = FilterParams {
                filter_cap: cap,
                ..FilterParams::default()
            };
            let mut energy = 0.;
            for i in 0..9600 {
                let t = i as f64 / 48000.;
                let y = ota.tick(
                    1e-5 * (std::f64::consts::TAU * hz * t).sin(),
                    1000.,
                    0.75,
                    48000.,
                    &p,
                );
                if i >= 4800 {
                    energy += y * y;
                }
            }
            (energy / 2400.).sqrt() / 1e-5
        };
        let peak = gain(1000., 10.);
        assert!((peak - 0.48 / 0.53).abs() < 1e-4);
        assert!(gain(100., 10.) < peak * 0.1 && gain(10000., 10.) < peak * 0.1);
        assert!((gain(2000., 5.) - peak).abs() < 1e-4);
    }
    #[test]
    fn lab440_bandpass_stays_finite_under_fast_sweeps() {
        for sr in [8000., 44100., 48000., 96000.] {
            let mut v = Bandpass::default();
            let mut p = FilterParams {
                drive: 1.,
                ..FilterParams::default()
            };
            for i in 0..24000 {
                let d = if i % 23 < 13 { 1. } else { 0. };
                p.filter_cap = (5. + 10. * d) as f32;
                let y = v.tick((i as f64 * 0.427).sin(), 30. + 70000. * d, 1., sr, &p);
                assert!(y.is_finite() && y.abs() < 10.);
            }
        }
    }
}
