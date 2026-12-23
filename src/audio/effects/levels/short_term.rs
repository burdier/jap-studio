//! Stereo K-weighted short-term loudness. Accumulate 30 non-overlapping
//! 100 ms blocks instead of retaining three seconds of PCM per meter.
//! Reference tests compare the completed windows with the master EBU meter.
use std::{
    cell::UnsafeCell,
    sync::atomic::{
        AtomicBool, AtomicU32, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    },
};

#[derive(Default)]
pub(super) struct ShortTerm {
    // Odd generations request analysis. Changing generation invalidates history.
    generation: AtomicU32,
    busy: AtomicBool,
    audio: UnsafeCell<Window>,
    result: AtomicU64,
    published: AtomicU32,
    ticks: AtomicU32,
}

// Only the winning audio callback can access Window. A second callback
// skips this probe and invalidates the incomplete window without blocking.
// UI readers use the atomic snapshot exclusively.
unsafe impl Sync for ShortTerm {}

impl ShortTerm {
    pub fn enable(&self, on: bool) {
        if (self.generation.load(Relaxed) & 1 != 0) != on {
            self.generation.fetch_add(1, Release);
        }
    }
    pub fn invalidate(&self) {
        self.generation.fetch_add(2, Release);
    }
    pub fn ticks(&self) -> u32 {
        self.ticks.load(Relaxed)
    }
    pub fn read(&self) -> Option<(f32, f32)> {
        let generation = self.generation.load(Acquire);
        if generation & 1 == 0 || self.published.load(Acquire) != generation {
            return None;
        }
        let bits = self.result.load(Relaxed);
        let energy = f32::from_bits(bits as u32);
        let peak = f32::from_bits((bits >> 32) as u32);
        let lu = ebur128::energy_to_loudness(f64::from(energy)) as f32;
        Some((lu, peak))
    }
    #[inline]
    pub fn capture(&self, frames: &[[f32; 2]], rate: u32, valid: bool) {
        let generation = self.generation.load(Acquire);
        if generation & 1 == 0 {
            return;
        }
        if !valid
            || !(8000..=384000).contains(&rate)
            || self
                .busy
                .compare_exchange(false, true, Acquire, Relaxed)
                .is_err()
        {
            self.invalidate();
            return;
        }
        // SAFETY: exclusive access until the release below. No references escape.
        let window = unsafe { &mut *self.audio.get() };
        if window.rate != rate || window.generation != generation {
            self.published.store(0, Release);
            *window = Window::new(rate, generation);
        }
        if let Some((energy, peak)) = window.add(frames) {
            self.result.store(
                u64::from(energy.to_bits()) | (u64::from(peak.to_bits()) << 32),
                Relaxed,
            );
            self.published.store(generation, Release);
        }
        self.ticks.fetch_add(1, Relaxed);
        self.busy.store(false, Release);
    }
}

#[derive(Default)]
struct Window {
    generation: u32,
    rate: u32,
    shelf: Section,
    highpass: Section,
    energy: [f64; 30],
    peak: [f32; 30],
    slot: usize,
    filled: usize,
    used: usize,
    partial: f64,
    maximum: f32,
}
impl Window {
    fn new(rate: u32, generation: u32) -> Self {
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
            rate,
            generation,
            shelf,
            highpass,
            ..Self::default()
        }
    }
    fn add(&mut self, mut frames: &[[f32; 2]]) -> Option<(f32, f32)> {
        let block = ((self.rate + 5) / 10) as usize;
        let mut ready = None;
        while !frames.is_empty() {
            let count = (block - self.used).min(frames.len());
            let (part, rest) = frames.split_at(count);
            frames = rest;
            for &[l, r] in part {
                let [a, b] = self.highpass.tick(self.shelf.tick([l as f64, r as f64]));
                self.partial += a * a + b * b;
                self.maximum = self.maximum.max(l.abs()).max(r.abs());
            }
            self.used += count;
            if self.used == block {
                self.used = 0;
                self.energy[self.slot] = std::mem::take(&mut self.partial);
                self.peak[self.slot] = std::mem::take(&mut self.maximum);
                self.slot = (self.slot + 1) % 30;
                self.filled = (self.filled + 1).min(30);
                self.highpass.flush();
                self.shelf.flush();
                if self.filled == 30 {
                    let mean = self.energy.iter().sum::<f64>() / (block * 30) as f64;
                    ready = Some((mean as f32, self.peak.iter().copied().fold(0., f32::max)));
                }
            }
        }
        ready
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matches_ebu_short_term_across_rates_and_irregular_buffers() {
        for rate in [44100u32, 48000, 96000] {
            let meter = ShortTerm::default();
            meter.enable(true);
            let mut reference = ebur128::EbuR128::new(2, rate, ebur128::Mode::S).unwrap();
            for second in 0..5 {
                let data: Vec<_> = (0..rate)
                    .map(|i| {
                        let t = i as f32 * std::f32::consts::TAU / rate as f32;
                        [
                            (55. * t).sin() * 0.15 + (220. * t).sin() * 0.03,
                            (8000. * t).sin() * 0.02 * (second + 1) as f32,
                        ]
                    })
                    .collect();
                reference.add_frames_f32(data.as_flattened()).unwrap();
                for chunk in data.chunks([127, 256, 511][second % 3]) {
                    meter.capture(chunk, rate, true);
                }
                if second < 2 {
                    assert!(meter.read().is_none());
                    continue;
                }
                let actual = meter.read().unwrap().0 as f64;
                let expected = reference.loudness_shortterm().unwrap();
                assert!(
                    (actual - expected).abs() < 0.01,
                    "{rate}: {actual} vs {expected}"
                );
            }
        }
    }
    #[test]
    fn discards_stale_windows_and_expires_peaks() {
        let meter = ShortTerm::default();
        let silence = vec![[0.; 2]; 48000 * 3];
        meter.enable(true);
        meter.capture(&[[1., 0.]], 48000, true);
        meter.capture(&silence[1..], 48000, true);
        assert_eq!(meter.read().unwrap().1, 1.);
        meter.capture(&silence[..4800], 48000, true);
        assert_eq!(meter.read().unwrap().1, 0.);
        meter.capture(&silence, 44100, true);
        assert!(meter.read().unwrap().0 < -80.);
        meter.capture(&silence[..512], 48000, true);
        assert!(meter.read().is_none());
        meter.capture(&silence, 48000, true);
        meter.enable(false);
        meter.enable(true);
        assert!(meter.read().is_none());
        meter.capture(&silence, 48000, true);
        meter.capture(&[[f32::NAN, 0.]], 48000, false);
        assert!(meter.read().is_none());
    }
}
