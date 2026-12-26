//! Parallel distortion return. Keep the fundamental path and shape only the
//! added harmonics. None of the filters is in series with the dry signal.
use super::super::character::soft_pair;
use super::{
    Rates,
    cell::{Settings, differential_pair, diode, flush},
    split,
};
use std::f64::consts::PI;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) struct Poles {
    sub: f64,
    bass: f64,
    body: f64,
    edge: f64,
    roll: f64,
    charge: f64,
}

impl Poles {
    pub fn new(rate: f64) -> Self {
        let pole = |hz: f64| {
            let g = (PI * (hz / rate).min(0.42)).tan();
            g / (1. + g)
        };
        Self {
            sub: pole(78.),
            bass: pole(260.),
            body: pole(630.),
            edge: pole(5200.),
            roll: pole(7600.),
            charge: -(-1000. / (rate * 2.8)).exp_m1(),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Memory {
    sub: f64,
    bass: f64,
    low: f64,
    high: f64,
    body: f64,
    edge: f64,
    previous: f64,
    charge: f64,
    dc: f64,
    roll: f64,
    feedback: f64,
}

// Subtract the operating point and divide by its derivative. Each law
// therefore has unit gain for a weak signal, even with asymmetric bias.
// The Live path integrates the first waveshaper over the voltage segment.
#[inline]
fn transfer(kind: usize, a: f64, z: f64, bias: f64) -> f64 {
    let bias = 0.50 * bias + [0.18, 0., -0.19, 0.08][kind];
    let (u, v) = (a + bias, z + bias);
    let norm = (1. + bias * bias).sqrt();
    match kind {
        0 => (soft_pair(u, v) - bias / norm) * norm.powi(3),
        1 => {
            let zero = bias.tanh();
            (differential_pair(u, v) - zero) / (1. - zero * zero)
        }
        2 => {
            // Positive grid conduction with a rounded plate limit.
            let grid = 1. + soft_pair(u, v);
            let zero = 1. + bias / norm;
            (grid * grid.sqrt() - zero * zero.sqrt()) * norm.powi(3) / (1.5 * zero.sqrt())
        }
        _ => (diode(u, v) - bias.asinh()) * norm,
    }
}

impl Memory {
    #[inline]
    pub fn tick(&mut self, x: f64, p: Settings, r: &Rates, body: f64) -> f64 {
        let g = r.poles;
        let d = p.depth;
        let (bass, upper) = split(x, &mut self.bass, g.bass);
        let (low, _) = split(bass, &mut self.low, g.bass);
        let (sub, _) = split(x, &mut self.sub, g.sub);
        let (chest, _) = split(x, &mut self.body, g.body);
        let (_, mid) = split(upper, &mut self.high, g.bass);
        let (input, air) = split(mid, &mut self.edge, g.edge);

        // Reduce intermodulation between the bass and the rest of a chord.
        // A bass-only even return adds an octave without clipping the sub.
        let v = low * (3. + 7. * d);
        let asymmetry = [0.43, 0.27, 0.60, 0.35][p.kind] + 0.32 * p.bias;
        let even = low * v / (1. + v * v) * asymmetry * body;

        // A leaky, band-limited local return. The input drives the supply,
        // independent of the loop and makeup gain.
        let z = input + p.feedback * self.feedback;
        let delta = input.abs() - self.charge;
        self.charge = flush(self.charge + if delta > 0. { g.charge } else { r.sag } * delta);
        let gain = (1. + 22. * d * d) / (1. + 2.5 * d * self.charge);
        let previous = if r.studio { z } else { self.previous };
        self.previous = flush(z);
        let distorted = transfer(p.kind, previous * gain, z * gain, p.bias) / gain;
        let nonlinear = distorted - (previous + z) * 0.5;
        let residue = 0.78 * nonlinear + even;
        let ac = residue - self.dc;
        self.dc = flush(self.dc + r.dc * ac);
        let (color, _) = split(ac, &mut self.roll, g.roll);
        self.feedback = flush(0.45 * color / (1. + color.abs()));
        let contour = body * (0.48 * (chest - sub) - 0.35 * air);
        let y = x + d * (color + contour);
        // Round the rail only above nominal headroom, before the user's
        // level trim. The knee and its first two derivatives join smoothly.
        let over = y.abs() - 1.45;
        let driven = if over > 0. && d > 0. {
            let t = over * (4. * d);
            (1.45 + over / (1. + t * t).sqrt()).copysign(y)
        } else {
            y
        };
        flush(driven * p.level)
    }
}

/// Static mid-band characteristic at rest for the patch editor.
pub fn curve(kind: usize, drive: f32, bias: f32, x: f32) -> f32 {
    if kind >= 4 {
        return x;
    }
    let d = f64::from(drive) * 0.01;
    let k = 1. + 22. * d * d;
    let z = f64::from(x) * k;
    x + (0.78 * d * (transfer(kind, z, z, f64::from(bias) * 0.01) - z) / k) as f32
}
