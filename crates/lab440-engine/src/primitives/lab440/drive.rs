//! Lab Drive. Fixed storage for three stereo circuits and one short patch transition.
mod cell;
pub(crate) use cell::differential_pair;
use cell::{Cell, Settings, flush};
use std::f64::consts::{PI, TAU};

pub const ORDERS: [[usize; 3]; 6] = [
    [0, 1, 2],
    [0, 2, 1],
    [1, 0, 2],
    [1, 2, 0],
    [2, 0, 1],
    [2, 1, 0],
];

#[derive(Clone, Copy, PartialEq)]
struct Rates {
    smooth: f64,
    dc: f64,
    sag: f64,
    fade: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Patch {
    kind: [usize; 3],
    mode: usize,
    order: usize,
    solo: usize,
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Channel {
    split: [f64; 2],
    cells: [Cell; 3],
}

// Bilinear RC. Take the complementary output by subtraction so the three
// clean paths sum to the input, including while moving either crossover.
#[inline]
fn split(x: f64, memory: &mut f64, g: f64) -> (f64, f64) {
    let delta = (x - *memory) * g;
    let low = *memory + delta;
    *memory = flush(low + delta);
    (low, x - low)
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Bank {
    patch: Patch,
    channels: [Channel; 2],
}

impl Bank {
    fn process(&mut self, input: [f32; 2], p: &[f64; 24], cv: f64, rates: &Rates) -> [f64; 2] {
        let patch = self.patch;
        let order = ORDERS[patch.order];
        let settings: [Settings; 3] = std::array::from_fn(|n| {
            let i = 8 + 5 * n;
            Settings {
                kind: patch.kind[n],
                depth: (p[i + 1] + cv * p[i + 4]).clamp(0., 1.),
                bias: p[i + 2],
                level: p[i + 3],
                feedback: p[4],
            }
        });
        std::array::from_fn(|ch| {
            let state = &mut self.channels[ch];
            let x = f64::from(input[ch]) * p[23];
            let (low, rest) = split(x, &mut state.split[0], p[0]);
            let (mid, high) = split(rest, &mut state.split[1], p[1]);
            let mut lanes = match patch.mode {
                0 => [low, mid, high],
                _ => [x; 3],
            };
            let mut series = x;
            let mut tap = f64::from(input[ch]);
            for (slot, (path, &circuit)) in lanes.iter_mut().zip(&order).enumerate() {
                let sample = if patch.mode == 1 { series } else { *path };
                if slot + 1 == patch.solo {
                    tap = sample;
                }
                *path = state.cells[circuit].tick(sample, settings[circuit], rates);
                series = *path;
            }
            let wet = match (patch.solo, patch.mode) {
                (1..=3, _) => lanes[patch.solo - 1],
                (_, 1) => series,
                (_, 2) => lanes.iter().sum::<f64>() / 3.,
                _ => lanes.iter().sum(),
            };
            tap + (wet * p[3] - tap) * p[2]
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Engine {
    rates: Rates,
    current: [f64; 24],
    target: [f64; 24],
    next: Patch,
    live: Bank,
    old: Bank,
    fade: usize,
    started: bool,
    rate: f64,
    cv: f64,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        let rate = sample_rate.clamp(8000., 768000.);
        Self {
            rate,
            rates: Rates {
                smooth: -(-1. / (rate * 0.004)).exp_m1(),
                dc: -(-TAU * 7. / rate).exp_m1(),
                sag: -(-1. / (rate * 0.042)).exp_m1(),
                fade: (rate * 0.005).round() as usize,
            },
            current: [0.; 24],
            target: [0.; 24],
            next: Patch::default(),
            live: Bank::default(),
            old: Bank::default(),
            fade: 0,
            started: false,
            cv: 0.,
        }
    }

    /// Descriptor control order. Convert dB and crossover coefficients at
    /// parameter rate and interpolate in the stable coefficient domain.
    pub fn configure(&mut self, raw: &[f32; 24]) {
        let choice = |i: usize, max: usize| (raw[i].round() as usize).min(max);
        self.next = Patch {
            solo: choice(5, 3),
            mode: choice(6, 2),
            order: choice(7, 5),
            kind: std::array::from_fn(|n| choice(8 + 5 * n, 4)),
        };
        for (i, &v) in raw.iter().enumerate() {
            let v = if v.is_finite() { f64::from(v) } else { 0. };
            self.target[i] = match i {
                0 | 1 => {
                    let g = (PI * (v / self.rate).clamp(0.00001, 0.45)).tan();
                    g / (1. + g)
                }
                3 | 11 | 16 | 21 | 23 => 10f64.powf(v.clamp(-48., 24.) / 20.),
                4 => v.clamp(0., 70.) * 0.01,
                _ => v.clamp(-100., 100.) * 0.01,
            };
        }
        if !self.started {
            self.current = self.target;
            self.live.patch = self.next;
        }
    }

    pub fn cv(&self) -> f32 {
        self.cv as f32
    }

    pub fn process(&mut self, frames: &mut [[f32; 2]], key: Option<&[[f32; 2]]>) {
        for (i, frame) in frames.iter_mut().enumerate() {
            self.started = true;
            // A further edit during the crossfade is picked up when it ends.
            if self.fade == 0 && self.live.patch != self.next {
                self.old = self.live;
                let previous = self.live.patch;
                self.live.patch = self.next;
                for channel in &mut self.live.channels {
                    for (n, c) in channel.cells.iter_mut().enumerate() {
                        if previous.kind[n] != self.next.kind[n]
                            || previous.order != self.next.order
                            || previous.mode != self.next.mode
                        {
                            *c = Cell::default();
                        }
                    }
                }
                self.fade = self.rates.fade;
            }
            let cv = key.and_then(|k| k.get(i)).map_or(0., |v| v[0]);
            let cv = if cv.is_finite() {
                cv.clamp(0., 1.) as f64
            } else {
                0.
            };
            self.cv = flush(self.cv + self.rates.smooth * (cv - self.cv));
            if self.current != self.target {
                for (v, t) in self.current.iter_mut().zip(self.target) {
                    *v = if (*v - t).abs() < 1e-10 {
                        t
                    } else {
                        *v + self.rates.smooth * (t - *v)
                    };
                }
            }
            let input = frame.map(|s| {
                if s.is_finite() {
                    s.clamp(-64., 64.)
                } else {
                    0.
                }
            });
            let mut wet = self
                .live
                .process(input, &self.current, self.cv, &self.rates);
            if self.fade > 0 {
                let old = self.old.process(input, &self.current, self.cv, &self.rates);
                let fade = self.fade as f64 / self.rates.fade as f64;
                for ch in 0..2 {
                    wet[ch] += (old[ch] - wet[ch]) * fade;
                }
                self.fade -= 1;
            }
            for ch in 0..2 {
                frame[ch] = wet[ch] as f32;
            }
        }
    }
}

/// Static transfer for the rack display at rest, before the return builds up.
pub fn curve(kind: usize, drive: f32, bias: f32, x: f32) -> f32 {
    let mut cell = Cell::default();
    let spec = Settings {
        kind,
        depth: drive as f64 * 0.01,
        bias: bias as f64 * 0.01,
        level: 1.,
        feedback: 0.,
    };
    let r = Rates {
        smooth: 0.,
        sag: 0.,
        dc: 0.,
        fade: 1,
    };
    cell.tick(x as f64, spec, &r);
    cell.tick(x as f64, spec, &r) as f32
}
