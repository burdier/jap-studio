//! Stereo pair of variable-clock bucket lines. 256 capacitor stages hand
//! charge between two phases (128 input samples per line). The combined
//! transfer loss is folded into the wet trim. Input and output RC filters
//! limit clock images. Reference: Raffel & Smith, DAFx 2010, §2–3.
//! The dry center passes through unchanged, including in a mono fold-down.
use std::f64::consts::TAU;

#[derive(Clone)]
struct Line {
    buckets: [f64; 128],
    pos: usize,
    clock: f64,
    prev: f64,
    held: f64,
    lp: [f64; 2],
}

impl Line {
    fn new() -> Self {
        Self {
            buckets: [0.; 128],
            pos: 0,
            clock: 0.,
            prev: 0.,
            held: 0.,
            lp: [0.; 2],
        }
    }
    fn tick(&mut self, input: f64, step: f64, rate: f64) -> f64 {
        // Integrate the held level for the exact fraction on each side of
        // every clock edge. At 8 kHz the fastest line needs at most 6 edges.
        let mut edge = 1. - self.clock;
        let mut last = 0.;
        let mut area = 0.;
        for _ in 0..6 {
            if edge > step {
                break;
            }
            let frac = edge / step;
            area += self.held * (frac - last);
            self.held = self.buckets[self.pos];
            self.buckets[self.pos] = self.prev + frac * (input - self.prev);
            self.pos = (self.pos + 1) & 127;
            last = frac;
            edge += 1.;
        }
        self.clock = (self.clock + step).fract();
        self.prev = input;
        area += self.held * (1. - last);
        self.lp[0] += rate * (area - self.lp[0]);
        self.lp[1] += rate * (self.lp[0] - self.lp[1]);
        self.lp[1]
    }
}

#[derive(Clone)]
pub struct Ensemble {
    lines: [Line; 2],
    phase: f64,
    dt: f64,
    hp: f64,
    lp: f64,
    slew: f64,
    low: [f64; 2],
    band: [f64; 3],
    amount: f64,
    running: bool,
}
impl Ensemble {
    pub fn new(sr: u32) -> Self {
        let dt = 1. / sr.max(8000) as f64;
        Self {
            lines: [Line::new(), Line::new()],
            phase: 0.,
            dt,
            hp: -(-TAU * 170. * dt).exp_m1(),
            lp: -(-TAU * 6300. * dt).exp_m1(),
            slew: -(-dt / 0.008).exp_m1(),
            low: [0.; 2],
            band: [0.; 3],
            amount: 0.,
            running: false,
        }
    }
    pub fn reset(&mut self) {
        if self.running {
            self.lines = [Line::new(), Line::new()];
            self.band = [0.; 3];
            self.low = [0.; 2];
            self.phase = 0.;
            self.amount = 0.;
            self.running = false;
        }
    }
    pub fn process(&mut self, l: f32, r: f32, mix: f32, speed: f32) -> (f32, f32) {
        if mix == 0. && self.amount < 1e-6 {
            self.reset();
            return (l, r);
        }
        self.running = true;
        self.amount += self.slew * (f64::from(mix) - self.amount);
        self.phase = (self.phase + self.dt * (0.12 + 1.88 * f64::from(speed).powi(2))).fract();
        let lfo = (self.phase * TAU).sin();
        let mut x = 0.5 * f64::from(l + r);
        // Keep the bass anchored. Only the upper band feeds the two clocks.
        for z in &mut self.low {
            *z += self.hp * (x - *z);
            x -= *z;
        }
        for z in &mut self.band {
            *z += self.lp * (x - *z);
            x = *z;
        }
        let a = self.lines[0].tick(x, 128. * self.dt / (0.0054 + 0.0018 * lfo), self.lp);
        let b = self.lines[1].tick(x, 128. * self.dt / (0.0057 - 0.0018 * lfo), self.lp);
        let side = (self.amount * 0.67 * (a - b)) as f32;
        (l + side, r - side)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lab440_ensemble_keeps_center_and_suppresses_low_side_energy() {
        for sr in [8000, 44100, 48000, 96000] {
            let side = |hz: f64| {
                let mut unit = Ensemble::new(sr);
                let mut power = 0.;
                for i in 0..sr {
                    let x = (0.25 * (TAU * i as f64 * hz / sr as f64).sin()) as f32;
                    let (a, b) = unit.process(x, x, 1., 0.6);
                    assert!((a + b - 2. * x).abs() < 1e-7);
                    power += (a - b) * (a - b);
                }
                unit.reset();
                for _ in 0..2048 {
                    assert_eq!(unit.process(0., 0., 1., 0.6), (0., 0.));
                }
                power / sr as f32
            };
            let mid = side(730.);
            assert!(mid > 0.005 && side(46.) < mid * 0.01, "{sr}");
        }
    }
}
