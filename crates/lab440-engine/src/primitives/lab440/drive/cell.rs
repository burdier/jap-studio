//! Reduced circuit laws. Evaluate the mean over each voltage segment (ADAA1)
//! rather than point-sampling a corner. Each channel has its own supply and DC state.
use super::Rates;

// Also used by the synth's differential pair. Keep the original reduction order.
#[inline]
pub(crate) fn differential_pair(u: f64, v: f64) -> f64 {
    let log_cosh = |t: f64| t.abs() + (-2. * t.abs()).exp().ln_1p();
    if (v - u).abs() < 1e-6 {
        ((u + v) * 0.5).tanh()
    } else {
        (log_cosh(v) - log_cosh(u)) / (v - u)
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct Cell {
    pub(super) warm: super::warm::Memory,
    prev: f64,
    supply: f64,
    dc: f64,
    send: f64,
}

#[derive(Clone, Copy)]
pub(super) struct Settings {
    pub kind: usize,
    pub depth: f64,
    pub bias: f64,
    pub level: f64,
    pub feedback: f64,
}

// Current-driven antiparallel diodes: V / (n Vt) = asinh(I / (2 Is)).
pub(super) fn diode(u: f64, v: f64) -> f64 {
    let integral = |x: f64| x * x.asinh() - (1. + x * x).sqrt();
    if (v - u).abs() < 1e-5 {
        ((u + v) * 0.5).asinh()
    } else {
        (integral(v) - integral(u)) / (v - u)
    }
}

// Positive grid overdrive follows a 3/2 power law up to the plate supply.
// Integrate the flat region too when a sample straddles either rail.
fn triode(u: f64, v: f64) -> f64 {
    let current = |x: f64| {
        let y = x.clamp(0., 2.);
        y * y.sqrt()
    };
    let integral = |x: f64| current(x) * (0.4 * x.min(2.) + (x - 2.).max(0.));
    if (v - u).abs() < 1e-5 {
        current((u + v) * 0.5)
    } else {
        (integral(v) - integral(u)) / (v - u)
    }
}

#[inline]
pub(super) fn flush(x: f64) -> f64 {
    if x.abs() < 1e-20 { 0. } else { x }
}

impl Cell {
    #[inline]
    pub(super) fn tick(&mut self, x: f64, p: Settings, r: &Rates) -> f64 {
        if p.kind == 4 {
            self.prev = x;
            self.send = 0.;
            return x * p.level;
        }
        let d = p.depth;
        let z = x + p.feedback * self.send;
        self.supply = flush(self.supply + (z.abs() - self.supply) * r.sag);
        let k = (1. + 19. * d * d) / (1. + 0.72 * d * self.supply);
        let b = p.bias * 0.65;
        let v = z * k + b;
        // Fourfold interpolation and decimation handle aliases in Studio.
        // Evaluate at the actual sub-sample instead of applying a further
        // half-sample moving average at every stage in a cascade.
        let u = if r.studio { v } else { self.prev * k + b };
        self.prev = z;
        let (current, scale) = match p.kind {
            0 => {
                let offset = 0.23 * d + b;
                (
                    super::super::character::soft_pair(u + 0.23 * d, v + 0.23 * d)
                        - offset / (1. + offset * offset).sqrt(),
                    1.,
                )
            }
            1 => (differential_pair(u, v) - b.tanh(), 1.),
            2 => {
                let grid = 0.72 + b;
                (triode(u + 0.72, v + 0.72) - grid * grid.sqrt(), 1.5)
            }
            _ => (diode(u, v) - b.asinh(), 1.65),
        };
        // Return before makeup gain, with less than unity loop gain even
        // at the triode's steepest slope (1.5 * sqrt(2)). One sample delay.
        let ac = current - self.dc;
        self.dc = flush(self.dc + r.dc * ac);
        self.send = flush((ac / (k * if p.kind == 2 { 2.2 } else { 1. })).clamp(-1., 1.));
        let wet = ac * (1. + (0.29 * k).powi(2)).sqrt() / (scale * k);
        flush((x + d * (wet - x)) * p.level)
    }
}
