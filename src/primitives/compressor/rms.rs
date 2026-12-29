//! A causal, rectangular RMS detector. Unlike a one-pole power follower,
//! a transient leaves this window exactly N frames after entering it.
use super::StereoFrame;

pub(super) struct RmsWindow {
    history: Box<[StereoFrame]>,
    pub(super) pos: usize,
    pub(super) full: bool,
    power: [f64; 2],
    lap: [f64; 2],
    scale: f64,
    pub(super) floor: f32,
}

impl RmsWindow {
    pub(super) fn new(sr: f32, window_ms: f32) -> Self {
        let ms = if window_ms > 0. { window_ms } else { 5. };
        // Truncate fractional frames (5 ms at 44.1 kHz = 220 samples).
        // Bound memory even for a malformed rate. 200 ms at up to 768 kHz.
        let n = (f64::from(sr) * f64::from(ms) / 1000.).clamp(1., 153_600.) as usize;
        Self {
            history: vec![[0.; 2]; n].into_boxed_slice(),
            pos: 0,
            full: false,
            power: [0.; 2],
            lap: [0.; 2],
            scale: 1. / n as f64,
            floor: 0.,
        }
    }

    pub(super) fn reset(&mut self) {
        // Until the first wrap, unread slots are implicitly silent. Switching
        // modes or revisions does not allocate or clear a long buffer on RT.
        self.pos = 0;
        self.full = false;
        self.power = [0.; 2];
        self.lap = [0.; 2];
    }

    pub(super) fn len(&self) -> usize {
        self.history.len()
    }

    pub(super) fn push(&mut self, frame: StereoFrame) -> [f32; 3] {
        let old = if self.full {
            self.history[self.pos]
        } else {
            [0.; 2]
        };
        self.history[self.pos] = frame;
        for ch in 0..2 {
            let a = f64::from(frame[ch]);
            let b = f64::from(old[ch]);
            self.power[ch] += a * a - b * b;
            self.lap[ch] += a * a;
        }
        self.pos += 1;
        if self.pos == self.history.len() {
            // Rebase once per revolution to bound round-off after loud hits.
            self.pos = 0;
            self.full = true;
            self.power = self.lap;
            self.lap = [0.; 2];
        }
        let [l, r] = self.power.map(|x| (x.max(0.) * self.scale).sqrt() as f32);
        // Link after integration. A hard-panned hit should not disappear
        // into the other channel, and opposite polarities must not cancel.
        [l, r, l.max(r)]
    }
}
