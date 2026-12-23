//! Voice-local comparator, timing capacitor and output slew. The control
//! voltage changes conductance, so it never resets the capacitor mid-cycle.
use super::LabPatch;
use crate::devices::lab440::lfo::{LEN, Timing};

#[derive(Clone, Copy, Default)]
pub(super) struct Lfo {
    card: u32,
    // The sample rate is fixed at creation. A static rate CV keeps the
    // same RC coefficient, but the capacitor still advances every sample.
    last_base: f32,
    nominal_step: f64,
    trim: Option<[f32; LEN]>,
    timing: Timing,
    rate: f64,
    coeff: [f64; 2],
    slew: f64,
    cap: f64,
    down: bool,
    square: f64,
    pub(super) sample: [f32; 2],
}
impl Lfo {
    pub(super) fn new(rate: f64, card: u32) -> Self {
        Self {
            rate,
            card,
            ..Self::default()
        }
    }
    fn tune(&mut self, trim: [f32; LEN]) {
        let t = Timing::new(trim, self.card);
        self.trim = Some(trim);
        self.timing = t;
        self.slew = -(-1. / (t.edge * self.rate)).exp_m1();
        self.coeff = [
            ((2. - t.lower) / (2. - t.upper)).ln() / t.duty(),
            ((2. + t.upper) / (2. + t.lower)).ln() / (1. - t.duty()),
        ];
        self.cap = self.cap.clamp(t.lower, t.upper);
    }
    pub(super) fn tick(&mut self, p: &LabPatch, cv: f32) -> f32 {
        if self.trim != Some(p.lfo_trim) {
            self.tune(p.lfo_trim);
        }
        let t = self.timing;
        let base = if cv == 0. {
            p.lfo_rate
        } else {
            p.lfo_rate * (4. * cv.clamp(-1., 1.)).exp2()
        };
        let rail = if self.down { -2. } else { 2. };
        let ramp = if t.nominal {
            // Preserve the original arithmetic for existing sessions.
            if self.last_base != base || self.nominal_step == 0. {
                let hz = base.clamp(0.001, 400.) as f64;
                let dt = 2. * 3_f64.ln() * hz / self.rate;
                self.last_base = base;
                self.nominal_step = -(-dt).exp_m1();
            }
            self.cap += (rail - self.cap) * self.nominal_step;
            if self.cap.abs() >= 1. {
                self.cap = rail * 0.5 * (1. - 3. * (self.cap.abs() - 1.));
                self.down = !self.down;
            }
            self.cap
        } else {
            let step = t.hz(base) / self.rate;
            let mut remaining = step;
            // One sample spans at most 5% of a cycle at the minimum rate.
            // Even a narrow pulse can have at most two edges in this span.
            for _ in 0..3 {
                let (rail, trip) = if self.down {
                    (-2., t.lower)
                } else {
                    (2., t.upper)
                };
                let k = self.coeff[self.down as usize];
                let next = self.cap + (rail - self.cap) * -(-k * remaining).exp_m1();
                if (self.down && next > trip) || (!self.down && next < trip) {
                    self.cap = next;
                    break;
                }
                remaining -= ((rail - self.cap) / (rail - trip)).ln() / k;
                self.cap = trip;
                self.down = !self.down;
                if remaining <= 0. {
                    break;
                }
            }
            2. * (self.cap - t.lower) / (t.upper - t.lower) - 1.
        };
        let sign = if self.down { -1. } else { 1. };
        self.square += (sign - self.square) * self.slew;
        let tri = ramp as f32;
        let y = tri + p.lfo_shape * (self.square as f32 - tri);
        self.sample = [self.cap as f32, y];
        y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nominal_lfo_matches_fresh_coefficient_through_rate_and_cv_changes() {
        let mut p = LabPatch {
            lfo_trim: crate::devices::lab440::lfo::NEUTRAL,
            ..LabPatch::default()
        };
        let mut cached = Lfo::new(48000., 5);
        let mut reference = cached;
        for (rate, cv, trim) in [
            (2.466667, 0., 0.5),
            (8., 0., 0.5),
            (8., 0.75, 0.5),
            (8., 0.75, 0.7),
            (8., 0.75, 0.5),
            (1., -0.7, 0.5),
        ] {
            p.lfo_rate = rate;
            p.lfo_trim[2] = trim;
            for _ in 0..1024 {
                reference.nominal_step = 0.;
                assert_eq!(
                    cached.tick(&p, cv).to_bits(),
                    reference.tick(&p, cv).to_bits()
                );
                assert_eq!(cached.cap.to_bits(), reference.cap.to_bits());
                assert_eq!(cached.down, reference.down);
            }
        }
    }
    #[test]
    fn lab440_lfo_time_duty_and_voice_spread() {
        for sr in [8000., 44100., 48000., 96000.] {
            for trim in [
                [0.5, 0.5, 0.9, 0.5, 0.5, 0., 0.4, 0.5],
                [0.6, 0.4, 0.29, 0.75, 0.2, 1., 0.9, 0.1],
            ] {
                let p = LabPatch {
                    lfo_rate: 10.,
                    lfo_trim: trim,
                    ..LabPatch::default()
                };
                let mut o = Lfo::new(sr, 7);
                let t = Timing::new(trim, 7);
                let mut flips = vec![];
                for i in 0..sr as usize {
                    let was = o.down;
                    assert!(o.tick(&p, 0.).abs() <= 1.001);
                    if o.down != was {
                        flips.push(i);
                    }
                }
                let period = sr / t.hz(10.);
                assert!(((flips[3] - flips[1]) as f64 - period).abs() < 1.01);
                assert!(((flips[2] - flips[1]) as f64 - period * t.duty()).abs() < 1.01);
            }
        }
    }
    #[test]
    fn lab440_lfo_extremes_survive_automation() {
        let mut o = Lfo::new(8000., 9);
        let mut p = LabPatch::default();
        for i in 0..256 {
            p.lfo_trim = std::array::from_fn(|j| ((i >> j) & 1) as f32);
            p.lfo_rate = 40.;
            for _ in 0..100 {
                assert!(o.tick(&p, 1.).abs() <= 1.001);
            }
        }
    }
}
