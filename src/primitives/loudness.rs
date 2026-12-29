//! Streaming BS.1770 stereo energy shared by the rack and automatic gain.
//! A completed 100 ms block updates a three-second, fixed-size history.
use super::StereoFrame;

const BLOCKS: usize = 30;

pub struct Reading {
    /// Mean summed K-weighted power. LUFS = -0.691 + 10 log10(power).
    pub energy: f32,
    pub peak: f32,
    pub blocks: usize,
}

impl Reading {
    pub fn full(&self) -> bool {
        self.blocks == BLOCKS
    }
}

pub struct LoudnessWindow {
    block: usize,
    shelf: Section,
    highpass: Section,
    history: History,
}

#[derive(Default)]
struct History {
    energy: [f64; BLOCKS],
    peak: [f32; BLOCKS],
    slot: usize,
    filled: usize,
    used: usize,
    partial: f64,
    maximum: f32,
}

impl LoudnessWindow {
    pub fn new(rate: u32) -> Self {
        let rate = rate.clamp(8_000, 384_000);
        // BS.1770 pre-filter and RLB high-pass. Compute once per rate, in
        // double precision to avoid cancellation at the bottom of the band.
        let warp = |hz: f64| (std::f64::consts::PI * hz / rate as f64).tan();
        let k = warp(1681.974450955533);
        let v = 1.5848647011308556;
        let m = 1.2587209302325617;
        let q = 0.7071752369554196;
        let d = 1. + k / q + k * k;
        let shelf = Section::new(
            k,
            q,
            [
                (v + m * k / q + k * k) / d,
                2. * (k * k - v) / d,
                (v - m * k / q + k * k) / d,
            ],
        );
        let highpass = Section::new(warp(38.13547087602444), 0.5003270373238773, [1., -2., 1.]);
        Self {
            block: ((rate + 5) / 10) as usize,
            shelf,
            highpass,
            history: History::default(),
        }
    }

    pub fn reset(&mut self) {
        self.history = History::default();
        for section in [&mut self.shelf, &mut self.highpass] {
            section.z1 = [0.; 2];
            section.z2 = [0.; 2];
        }
    }

    #[inline]
    pub fn push(&mut self, frame: StereoFrame) -> Option<Reading> {
        self.push_with_power(frame).0
    }

    /// Expose the same filtered stereo sample energy for short onset
    /// estimates. The rack still reads completed 100 ms intervals only.
    #[inline]
    pub(super) fn push_with_power(&mut self, [l, r]: StereoFrame) -> (Option<Reading>, f64) {
        let [a, b] = self.highpass.tick(self.shelf.tick([l as f64, r as f64]));
        let h = &mut self.history;
        let power = a * a + b * b;
        h.partial += power;
        h.maximum = h.maximum.max(l.abs()).max(r.abs());
        h.used += 1;
        if h.used < self.block {
            return (None, power);
        }
        h.used = 0;
        h.energy[h.slot] = std::mem::take(&mut h.partial);
        h.peak[h.slot] = std::mem::take(&mut h.maximum);
        h.slot = (h.slot + 1) % BLOCKS;
        h.filled = (h.filled + 1).min(BLOCKS);
        self.highpass.flush();
        self.shelf.flush();
        (
            Some(Reading {
                energy: (h.energy.iter().sum::<f64>() / (self.block * h.filled) as f64) as f32,
                peak: h.peak.iter().copied().fold(0., f32::max),
                blocks: h.filled,
            }),
            power,
        )
    }
}

#[derive(Default)]
struct Section {
    b: [f64; 3],
    a: [f64; 2],
    z1: [f64; 2],
    z2: [f64; 2],
}
impl Section {
    fn new(k: f64, q: f64, b: [f64; 3]) -> Self {
        let d = 1. + k / q + k * k;
        Self {
            b,
            a: [2. * (k * k - 1.) / d, (1. - k / q + k * k) / d],
            ..Self::default()
        }
    }
    #[inline(always)]
    fn tick(&mut self, mut x: [f64; 2]) -> [f64; 2] {
        for (ch, sample) in x.iter_mut().enumerate() {
            let y = self.b[0] * *sample + self.z1[ch];
            self.z1[ch] = self.b[1] * *sample - self.a[0] * y + self.z2[ch];
            self.z2[ch] = self.b[2] * *sample - self.a[1] * y;
            *sample = y;
        }
        x
    }
    fn flush(&mut self) {
        for v in self.z1.iter_mut().chain(&mut self.z2) {
            if v.abs() < 1e-30 {
                *v = 0.;
            }
        }
    }
}
