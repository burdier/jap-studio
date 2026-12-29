//! Lab Drive. Fixed storage for three stereo circuits and one short patch transition.
mod cell;
mod output;
mod studio;
mod warm;
pub(crate) use cell::differential_pair;
use cell::{Cell, Settings, flush};
use std::f64::consts::{PI, TAU};
pub use studio::LATENCY;
use studio::{Front, Oversample};
pub use warm::curve as warm_curve;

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
    studio: bool,
    poles: warm::Poles,
    smooth: f64,
    dc: f64,
    sag: f64,
    fade: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Patch {
    warm: bool,
    kind: [usize; 3],
    mode: usize,
    order: usize,
    solo: usize,
    off: [bool; 3],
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

impl Patch {
    // The unfiltered top of the dry spectrum belongs to the high band only.
    // Otherwise each solo would include the same near-Nyquist residue.
    fn reference(self) -> f64 {
        if self.mode == 0 && matches!(self.solo, 1 | 2) {
            0.
        } else {
            1.
        }
    }
}

impl Bank {
    fn process(
        &mut self,
        input: [f64; 2],
        p: &[f64; 24],
        cv: f64,
        weight: f64,
        body: f64,
        rates: &Rates,
    ) -> [f64; 2] {
        let patch = self.patch;
        let order = ORDERS[patch.order];
        let settings: [Settings; 3] = std::array::from_fn(|n| {
            let i = 8 + 5 * n;
            Settings {
                kind: patch.kind[n],
                depth: weight * (p[i + 1] + cv * p[i + 4]).clamp(0., 1.),
                bias: p[i + 2],
                level: p[i + 3],
                feedback: p[4],
            }
        });
        std::array::from_fn(|ch| {
            let state = &mut self.channels[ch];
            let x = input[ch] * p[23];
            let (low, rest) = split(x, &mut state.split[0], p[0]);
            let (mid, high) = split(rest, &mut state.split[1], p[1]);
            let mut lanes = match patch.mode {
                0 => [low, mid, high],
                _ => [x; 3],
            };
            let mut series = x;
            let mut tap = input[ch];
            for (slot, (path, &circuit)) in lanes.iter_mut().zip(&order).enumerate() {
                let sample = if patch.mode == 1 { series } else { *path };
                if slot + 1 == patch.solo {
                    tap = sample;
                }
                *path = if patch.off[circuit] {
                    sample
                } else if patch.warm && patch.kind[circuit] < 4 {
                    state.cells[circuit]
                        .warm
                        .tick(sample, settings[circuit], rates, body)
                } else {
                    state.cells[circuit].tick(sample, settings[circuit], rates)
                };
                series = *path;
            }
            let wet = match (patch.solo, patch.mode) {
                (1..=3, _) => lanes[patch.solo - 1],
                _ if patch.off == [true; 3] => x,
                (_, 1) => series,
                (_, 2) => {
                    // A cable swap only changes monitoring order in parallel.
                    let mut fixed = [0.; 3];
                    for (slot, &circuit) in order.iter().enumerate() {
                        fixed[circuit] = lanes[slot];
                    }
                    fixed.iter().sum::<f64>() / 3.
                }
                _ => lanes.iter().sum(),
            };
            tap + (wet * p[3] - tap) * p[2]
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct Engine {
    rates: Rates,
    oversample: Oversample,
    front: Front,
    body: f64,
    body_target: f64,
    punch: f64,
    punch_target: f64,
    current: [f64; 24],
    target: [f64; 24],
    next: Patch,
    live: Bank,
    old: Bank,
    fade: usize,
    started: bool,
    rate: f64,
    silent: usize,
    cv: f64,
}

impl Engine {
    pub fn new(sample_rate: f64) -> Self {
        Self::at_rate(sample_rate, false)
    }

    fn at_rate(sample_rate: f64, studio: bool) -> Self {
        let rate = sample_rate.clamp(8000., 768000.) * if studio { 4. } else { 1. };
        Self {
            rate,
            oversample: Oversample::default(),
            front: Front::new(rate),
            body: 0.,
            body_target: 0.,
            punch: 0.,
            punch_target: 0.,
            rates: Rates {
                studio,
                poles: warm::Poles::new(rate),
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
            silent: 0,
            cv: 0.,
        }
    }

    /// New inserts use Studio. Older sessions have no quality control and
    /// retain the original native-rate transfer and latency.
    pub fn configure_extended(&mut self, raw: &[f32; 29]) {
        let studio = raw[24] >= 0.5;
        if self.rates.studio != studio {
            let base = self.rate / if self.rates.studio { 4. } else { 1. };
            *self = Self::at_rate(base, studio);
        }
        self.body_target = 0.;
        self.punch_target = if raw[28].is_finite() {
            f64::from(raw[28]).clamp(0., 100.) * 0.01
        } else {
            0.
        };
        if !self.started {
            self.punch = self.punch_target;
        }
        let legacy = std::array::from_fn(|i| raw[i]);
        self.configure(&legacy);
        self.next.off = std::array::from_fn(|i| raw[25 + i] >= 0.5);
        if !self.started {
            self.live.patch = self.next;
        }
    }
    /// Controls added after the original Live and fourfold patches.
    pub fn configure_voicing(&mut self, raw: &[f32; 31]) {
        self.configure_extended(raw.first_chunk().unwrap());
        self.next.warm = raw[29] >= 0.5;
        self.body_target = if raw[30].is_finite() {
            f64::from(raw[30]).clamp(0., 100.) * 0.01
        } else {
            0.
        };
        if !self.started {
            self.body = self.body_target;
            self.live.patch = self.next;
        }
    }

    /// Descriptor control order. Convert dB and crossover coefficients at
    /// parameter rate and interpolate in the stable coefficient domain.
    pub fn configure(&mut self, raw: &[f32; 24]) {
        let choice = |i: usize, max: usize| (raw[i].round() as usize).min(max);
        self.next = Patch {
            warm: false,
            solo: choice(5, 3),
            off: [false; 3],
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
            let cv = key.and_then(|k| k.get(i)).map_or(0., |v| v[0]);
            let cv = if cv.is_finite() {
                cv.clamp(0., 1.) as f64
            } else {
                0.
            };
            let input = frame.map(|s| {
                if s.is_finite() {
                    s.clamp(-64., 64.)
                } else {
                    0.
                }
            });
            // The ring cursors move even when all its samples are zero.
            // Count consecutive silent input and output frames before sleeping.
            *frame = if self.rates.studio {
                let (mut four, delayed_cv) = self.oversample.up(input, cv);
                let mut reference = 0.;
                for (phase, v) in four.iter_mut().enumerate() {
                    let raw = *v;
                    let (wet, gain) = self.step(raw, delayed_cv);
                    if phase == 1 {
                        reference = gain;
                    }
                    *v = std::array::from_fn(|i| wet[i] - gain * raw[i]);
                }
                self.oversample.down(input, four, reference)
            } else {
                self.step(input.map(f64::from), cv).0.map(|v| v as f32)
            };
            self.silent = if input == [0.; 2] && *frame == [0.; 2] && cv == 0. {
                self.silent.saturating_add(1)
            } else {
                0
            };
        }
    }

    pub fn resting(&self) -> bool {
        // Wait longer than both FIR spans. Check the slow controls and
        // feedback state too, so near-silent tails keep advancing.
        self.silent > 4 * LATENCY
            && self.front.quiet()
            && self.cv == 0.
            && self.body == self.body_target
            && self.punch == self.punch_target
            && self.fade == 0
            && self.next == self.live.patch
            && self.current == self.target
            && self.live.channels == [Channel::default(); 2]
    }

    #[inline]
    fn step(&mut self, input: [f64; 2], cv: f64) -> ([f64; 2], f64) {
        self.started = true;
        // A further edit during the crossfade is picked up when it ends.
        if self.fade == 0 && self.live.patch != self.next {
            self.old = self.live;
            let previous = self.live.patch;
            self.live.patch = self.next;
            for channel in &mut self.live.channels {
                for (n, c) in channel.cells.iter_mut().enumerate() {
                    if previous.warm != self.next.warm
                        || previous.kind[n] != self.next.kind[n]
                        || previous.off[n] != self.next.off[n]
                        || previous.mode != self.next.mode
                        || (previous.order != self.next.order
                            && match self.next.mode {
                                2 => false,
                                0 => {
                                    ORDERS[previous.order].iter().position(|&x| x == n)
                                        != ORDERS[self.next.order].iter().position(|&x| x == n)
                                }
                                _ => true,
                            })
                    {
                        *c = Cell::default();
                    }
                }
            }
            if previous.mode == 2
                && self.next.mode == 2
                && previous.solo == 0
                && self.next.solo == 0
                && previous.warm == self.next.warm
                && previous.kind == self.next.kind
                && previous.off == self.next.off
            {
                // No audible transition and no doubled work for a permutation.
                self.fade = 0;
            } else {
                self.fade = self.rates.fade;
            }
        }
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
        if self.body_target != self.body {
            self.body = if (self.body_target - self.body).abs() < 1e-10 {
                self.body_target
            } else {
                self.body + self.rates.smooth * (self.body_target - self.body)
            };
        }
        if self.punch_target != self.punch {
            self.punch = if (self.punch_target - self.punch).abs() < 1e-10 {
                self.punch_target
            } else {
                self.punch + self.rates.smooth * (self.punch_target - self.punch)
            };
        }
        // Link the detector, not the audio. Keep trims and branch routing
        // intact even at full protection, including while auditioning a solo.
        let weight = 1. - self.punch * self.front.attack(input);
        let mut reference = self.live.patch.reference();
        let mut wet = self.live.process(
            input,
            &self.current,
            self.cv,
            weight,
            self.body,
            &self.rates,
        );
        if self.fade > 0 {
            let old = self.old.process(
                input,
                &self.current,
                self.cv,
                weight,
                self.body,
                &self.rates,
            );
            let fade = self.fade as f64 / self.rates.fade as f64;
            for ch in 0..2 {
                wet[ch] += (old[ch] - wet[ch]) * fade;
            }
            reference += (self.old.patch.reference() - reference) * fade;
            self.fade -= 1;
        }
        (wet, reference)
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
        studio: false,
        poles: warm::Poles::default(),
        smooth: 0.,
        sag: 0.,
        dc: 0.,
        fade: 1,
    };
    cell.tick(x as f64, spec, &r);
    cell.tick(x as f64, spec, &r) as f32
}
