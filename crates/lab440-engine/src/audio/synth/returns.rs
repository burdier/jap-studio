//! Lab's stereo bus, after the voice mixer and ensemble, before the final limiter.
//! All delay storage is owned by this instance and allocated on preparation.
use crate::devices::lab440::fx::{self, Controls, *};

type Stereo = [f32; 2];
fn blend(dry: Stereo, wet: Stereo, mix: f32) -> Stereo {
    std::array::from_fn(|i| dry[i] * (1. - mix) + wet[i] * mix)
}
fn clean(x: f32) -> f32 {
    if x.abs() < 1e-20 {
        0.
    } else {
        x.clamp(-8., 8.)
    }
}

// Reset invalidates old samples in constant time. No buffer fills on the RT thread.
struct Line<const N: usize> {
    samples: Vec<[f32; N]>,
    head: usize,
    valid: usize,
}
impl<const N: usize> Line<N> {
    fn new(len: usize) -> Self {
        Self {
            samples: vec![[0.; N]; len],
            head: 0,
            valid: 0,
        }
    }
    fn read(&self, lag: usize) -> [f32; N] {
        if lag > self.valid {
            return [0.; N];
        }
        let i = if lag > self.head {
            self.head + self.samples.len() - lag
        } else {
            self.head - lag
        };
        self.samples[i]
    }
    fn push(&mut self, x: [f32; N]) {
        self.samples[self.head] = x;
        self.head += 1;
        if self.head == self.samples.len() {
            self.head = 0;
        }
        self.valid = (self.valid + 1).min(self.samples.len());
    }
}

// Crossfade taps on beat, tempo or size edits rather than repitching the echoes.
#[derive(Default)]
struct Tap {
    lag: usize,
    next: usize,
    fade: f32,
}
impl Tap {
    fn read<const N: usize>(&mut self, line: &Line<N>, lag: usize, step: f32) -> [f32; N] {
        if line.valid == 0 {
            self.lag = lag;
            self.next = lag;
            self.fade = 0.;
        }
        let a = line.read(self.lag);
        if self.next == self.lag {
            if self.lag == lag {
                return a;
            }
            self.next = lag;
        }
        let b = line.read(self.next);
        self.fade = (self.fade + step).min(1.);
        let y = std::array::from_fn(|i| a[i] * (1. - self.fade) + b[i] * self.fade);
        if self.fade >= 1. {
            self.lag = self.next;
            self.fade = 0.;
        }
        y
    }
}

struct Echo {
    line: Line<2>,
    tap: Tap,
    frames: usize,
}
impl Echo {
    fn process(&mut self, input: Stereo, c: &Controls, step: f32) -> Stereo {
        let y = self.tap.read(&self.line, self.frames, step);
        let cross = c.get(DELAY_CROSS);
        let fb = c.get(DELAY_FEEDBACK) * 0.94;
        // A mono source at full cross enters on the left and alternates sides.
        let send = blend(input, [(input[0] + input[1]) * 0.5, 0.], cross);
        let ret = blend(y, [y[1], y[0]], cross);
        self.line
            .push(std::array::from_fn(|i| clean(send[i] + fb * ret[i])));
        blend(input, y, c.get(DELAY_MIX))
    }
}

struct Room {
    lines: [Line<1>; 4],
    taps: [Tap; 4],
    frames: [usize; 4],
    feedback: [f32; 4],
    history: [f32; 4],
    damp: f32,
}
impl Room {
    fn configure(&mut self, c: &Controls, rate: f32) {
        let scale = 0.3 + 0.7 * c.get(REVERB_SIZE);
        self.frames = self
            .lines
            .each_ref()
            .map(|line| (line.samples.len() as f32 * scale).round() as usize);
        let decay = fx::decay(c.get(REVERB_DECAY));
        self.feedback = self
            .frames
            .map(|n| 0.001_f32.powf(n as f32 / (rate * decay)));
        let cutoff = 18000. * (1_f32 / 30.).powf(c.get(REVERB_DAMP));
        self.damp = (-std::f32::consts::TAU * cutoff / rate).exp();
    }
    fn reset(&mut self) {
        for line in &mut self.lines {
            line.valid = 0;
        }
        self.history = [0.; 4];
    }
    fn process(&mut self, [l, r]: Stereo, mix: f32, step: f32) -> Stereo {
        // Four unequal delays and an orthogonal Householder feedback matrix.
        // Stereo injection and pickup are distinct so mono input also diffuses.
        for i in 0..4 {
            let [x] = self.taps[i].read(&self.lines[i], self.frames[i], step);
            self.history[i] = clean(x + (self.history[i] - x) * self.damp);
        }
        let [a, b, c, d] = self.history;
        let half = (a + b + c + d) * 0.5;
        let send = [l, r, -r, -l];
        for (i, x) in send.into_iter().enumerate() {
            self.lines[i].push([clean(
                0.35 * x + (self.history[i] - half) * self.feedback[i],
            )]);
        }
        blend([l, r], [(a - c) * 0.8, (b - d) * 0.8], mix)
    }
}

struct Compressor {
    peak: f32,
    attack: f32,
    release: f32,
    threshold: f32,
    slope: f32,
}
impl Compressor {
    fn process(&mut self, input: Stereo, mix: f32) -> Stereo {
        let target = input[0].abs().max(input[1].abs());
        let slew = if target > self.peak {
            self.attack
        } else {
            self.release
        };
        self.peak = clean(self.peak + slew * (target - self.peak));
        if self.peak <= self.threshold {
            return input;
        }
        let gain = (self.threshold / self.peak).powf(self.slope);
        input.map(|x| x * (1. + mix * (gain - 1.)))
    }
}

pub(super) struct Returns {
    rate: f32,
    step: f32,
    key: Option<(Controls, f32)>,
    comp: Compressor,
    echo: Echo,
    room: Room,
}
impl Returns {
    pub(super) fn new(sr: u32) -> Self {
        let rate = sr.clamp(8000, 768000) as f32;
        Self {
            rate,
            step: 1. / (0.02 * rate),
            key: None,
            comp: Compressor {
                peak: 0.,
                attack: 1. - (-1. / (rate * 0.004)).exp(),
                release: 1. - (-1. / (rate * 0.12)).exp(),
                threshold: 1.,
                slope: 0.,
            },
            // The slowest supported whole note is 12 seconds at 20 bpm.
            echo: Echo {
                line: Line::new(12 * rate as usize),
                tap: Tap::default(),
                frames: 1,
            },
            room: Room {
                lines: [0.0297, 0.0371, 0.0437, 0.0533]
                    .map(|s| Line::new((rate * s).round() as usize)),
                taps: Default::default(),
                frames: [1; 4],
                feedback: [0.; 4],
                history: [0.; 4],
                damp: 0.,
            },
        }
    }
    pub(super) fn engaged(&self) -> bool {
        self.key.is_some()
    }
    pub(super) fn reset(&mut self) {
        self.key = None;
        self.comp.peak = 0.;
        self.echo.line.valid = 0;
        self.room.reset();
    }
    pub(super) fn configure(&mut self, c: &Controls, bpm: f32, connected: bool) -> bool {
        if !connected || !c.active() {
            if self.key.is_some() {
                self.reset();
            }
            return false;
        }
        if self.key == Some((*c, bpm)) {
            return true;
        }
        if c.get(DELAY_MIX) > 0. {
            self.echo.frames = (c.seconds(bpm) * self.rate).round() as usize;
        } else {
            self.echo.line.valid = 0;
        }
        if c.get(REVERB_MIX) > 0. {
            self.room.configure(c, self.rate);
        } else {
            self.room.reset();
        }
        if c.get(COMP_MIX) > 0. {
            self.comp.threshold = 10_f32.powf(fx::threshold(c.get(COMP_THRESHOLD)) / 20.);
            self.comp.slope = 1. - 1. / fx::ratio(c.get(COMP_RATIO));
        } else {
            self.comp.peak = 0.;
        }
        self.key = Some((*c, bpm));
        true
    }
    pub(super) fn process(&mut self, mut input: Stereo, c: &Controls) -> Stereo {
        if c.get(COMP_MIX) > 0. {
            input = self.comp.process(input, c.get(COMP_MIX));
        }
        if c.get(DELAY_MIX) > 0. {
            input = self.echo.process(input, c, self.step);
        }
        if c.get(REVERB_MIX) > 0. {
            input = self.room.process(input, c.get(REVERB_MIX), self.step);
        }
        input
    }
}

#[cfg(test)]
mod tests;
