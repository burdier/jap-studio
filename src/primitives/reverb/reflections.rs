//! Specular arrivals run beside the late field. The first arrival defines
//! pre-delay. Size changes the spacing and stereo spread of the later paths.
use crate::StereoFrame;

const HISTORY: usize = 6144; // 32 ms at 192 kHz

pub(super) struct Reflections {
    frames: Box<[StereoFrame]>,
    pos: usize,
    valid: usize,
}

impl Reflections {
    pub(super) fn new() -> Self {
        Self {
            frames: vec![[0.; 2]; HISTORY].into_boxed_slice(),
            pos: 0,
            valid: 0,
        }
    }

    pub(super) fn reset(&mut self) {
        self.valid = 0;
    }

    // Three irregular wall paths per side, before the first late FDN tap.
    pub(super) fn paths(rate: f32, size: f32) -> [usize; 6] {
        [0.0031, 0.0047, 0.0097, 0.0081, 0.0151, 0.0187]
            .map(|s| ((s * rate * size).round() as usize).clamp(1, HISTORY - 1))
    }

    #[inline]
    pub(super) fn process(&mut self, input: StereoFrame, taps: [usize; 6]) -> StereoFrame {
        let tap = |i: usize, ch: usize| {
            let delay = taps[i];
            if delay <= self.valid {
                self.frames[(self.pos + HISTORY - delay) % HISTORY][ch]
            } else {
                0.
            }
        };
        let l = 0.44 * input[0] + 0.30 * tap(0, 1) - 0.22 * tap(2, 0) + 0.15 * tap(4, 1);
        let r = 0.44 * input[1] + 0.30 * tap(1, 0) - 0.22 * tap(3, 1) + 0.15 * tap(5, 0);
        self.frames[self.pos] = input;
        self.pos = (self.pos + 1) % HISTORY;
        self.valid = (self.valid + 1).min(HISTORY);
        [l, r]
    }
}
