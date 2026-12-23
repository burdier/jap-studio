//! Bipolar Schmitt relaxation oscillator. Two timing branches share a capacitor.
//! Rate CV scales the nominal conductance, calibrated for 100 kΩ and 1 µF.
//! Component spreads are illustrative manufacturing limits, not a measured unit.
use super::*;

pub const R: u16 = HQ + 1;
pub const C: u16 = R + 1;
pub const SKEW: u16 = C + 1;
pub const HIGH: u16 = SKEW + 1;
pub const LOW: u16 = HIGH + 1;
pub const SPREAD_RC: u16 = LOW + 1;
pub const TEMP: u16 = SPREAD_RC + 1;
pub const EDGE: u16 = TEMP + 1;
pub const LEN: usize = (EDGE - R + 1) as usize;
pub const NEUTRAL: [f32; LEN] = [0.5, 0.5, 0.5, 0.5, 0.5, 0., 0.4, 0.5];
pub fn readout(id: u16, x: f32) -> String {
    match id {
        R => format!("{:.1} kΩ", 100. * 16_f32.powf(x - 0.5)),
        C => format!("{:.3} µF", 16_f32.powf(x - 0.5)),
        SKEW => format!("{:.0}% ↑", 10. + 80. * x),
        HIGH => format!("+{:.2} V", 0.4 + 1.2 * x),
        LOW => format!("−{:.2} V", 0.4 + 1.2 * x),
        SPREAD_RC => format!("±{:.1}%", 5. * x),
        TEMP => format!("{:.1} °C", 5. + 50. * x),
        EDGE => format!("{:.0} µs", 300. * 100_f32.powf(x - 0.5)),
        _ => unreachable!(),
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub upper: f64,
    pub lower: f64,
    pub rise: f64,
    pub fall: f64,
    pub edge: f64,
    pub nominal: bool,
}
impl Timing {
    pub fn new(trim: [f32; LEN], card: u32) -> Self {
        let [r, c, skew, high, low, spread, temp, edge] = trim.map(f64::from);
        // Each physical voice has fixed, reproducible errors. The two branch
        // resistors are 1% parts, film C is 5%. Reference temperature is 25 °C.
        let error = |index: u32| {
            let mut x = (card % 32 + 1).wrapping_mul(0x9e3779b9) ^ index.wrapping_mul(0x85ebca6b);
            x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
            x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
            (2. * f64::from(x ^ (x >> 16)) / f64::from(u32::MAX) - 1.) * spread
        };
        let dt = 50. * (temp - f64::from(0.4_f32));
        let r = 100_000. * 16_f64.powf(r - 0.5) * (1. + 50e-6 * dt);
        let c = 1e-6 * 16_f64.powf(c - 0.5) * (1. + 0.05 * error(3)) * (1. + 400e-6 * dt);
        let upper = 0.4 + high * 1.2 + 0.003 * error(4);
        let lower = -0.4 - low * 1.2 + 0.003 * error(5);
        // Time in units of the nominal cycle. Limits are inside ±2 V.
        let rc = r * c / (0.2 * 3_f64.ln());
        let rise =
            rc * (0.2 + 1.6 * skew) * (1. + 0.01 * error(1)) * ((2. - lower) / (2. - upper)).ln();
        let fall =
            rc * (1.8 - 1.6 * skew) * (1. + 0.01 * error(2)) * ((2. + upper) / (2. + lower)).ln();
        Self {
            upper,
            lower,
            rise,
            fall,
            edge: 0.0003 * 100_f64.powf(edge - 0.5),
            nominal: trim == NEUTRAL,
        }
    }
    pub fn hz(self, rate: f32) -> f64 {
        (f64::from(rate) / (self.rise + self.fall)).clamp(0.001, 400.)
    }
    pub fn duty(self) -> f64 {
        self.rise / (self.rise + self.fall)
    }
    /// Periodic solution of the capacitor and the RC-filtered comparator.
    /// Used for the bench preview when no voice is being measured.
    pub fn preview(self, rate: f32, shape: f32, phase: f64) -> [f32; 2] {
        let d = self.duty();
        let up = phase < d;
        let period = 1. / self.hz(rate);
        let a = (-d * period / self.edge).exp();
        let b = (-(1. - d) * period / self.edge).exp();
        let v0 = (-1. + 2. * b - a * b) / (1. - a * b);
        let v1 = 1. + (v0 - 1.) * a;
        let (from, to, start, fraction, branch, sign) = if up {
            (self.lower, self.upper, v0, phase / d, d, 1.)
        } else {
            (
                self.upper,
                self.lower,
                v1,
                (phase - d) / (1. - d),
                1. - d,
                -1.,
            )
        };
        let rail = sign * 2.;
        let cap = rail + (from - rail) * ((to - rail) / (from - rail)).powf(fraction);
        let square = sign + (start - sign) * (-fraction * branch * period / self.edge).exp();
        let ramp = 2. * (cap - self.lower) / (self.upper - self.lower) - 1.;
        [
            cap as f32,
            (ramp + f64::from(shape) * (square - ramp)) as f32,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_rc_timing_is_calibrated() {
        let t = Timing::new(NEUTRAL, 0);
        assert!((t.hz(5.) - 5.).abs() < 1e-9);
        for i in [0, 1] {
            let mut x = NEUTRAL;
            x[i] = 0.75;
            assert!((Timing::new(x, 0).hz(5.) - 2.5).abs() < 1e-9);
        }
        let mut x = NEUTRAL;
        x[2] = 1.;
        let t = Timing::new(x, 0);
        assert!((t.duty() - 0.9).abs() < 1e-9);
        assert!((t.hz(5.) - 5.).abs() < 1e-9);
        x[5] = 1.;
        assert_ne!(Timing::new(x, 0).hz(5.), Timing::new(x, 4).hz(5.));
        assert_eq!(Timing::new(x, 0).hz(5.), Timing::new(x, 32).hz(5.));
        let before = Timing::new(x, 0).hz(5.);
        x[6] = 1.;
        assert!(Timing::new(x, 0).hz(5.) < before);
    }
}
