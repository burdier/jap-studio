//! A bounded description of the last separated sound. Compare each slice
//! before replacing it in place. Keep the first stereo frame and slice energies.
use super::onset::measured;
use super::{DRY_GATE, WET_GATE};

const SLICES: usize = 200;
const MATCH: f32 = 0.99;
const REPEAT_MARGIN: f32 = 0.925; // about -0.68 dBFS, below the final peak guard

#[derive(Default)]
struct Moments {
    energy: [f64; 2],
    time: [f64; 2],
    second: f64,
}

impl Moments {
    fn add(&mut self, t: f64, power: [f64; 2]) {
        for (i, x) in power.into_iter().enumerate() {
            self.energy[i] += x;
            self.time[i] += x * t;
        }
        self.second += t * t * power[1];
    }

    fn profile(&self, frames: u32) -> Option<Profile> {
        let [dry, wet] = self.energy;
        if dry <= f64::from(DRY_GATE) * f64::from(frames)
            || wet <= f64::from(WET_GATE) * f64::from(frames)
        {
            return None;
        }
        // Centroids in seconds. For a long, steady phrase with little
        // redistribution of energy, let the regular LUFS window do its job.
        let center = self.time[1] / wet;
        let shift = self.time[0] / dry - center;
        let variance = (self.second / wet - center * center).max(0.);
        if variance > 0.30_f64.powi(2) && shift.abs() < 0.050 {
            return None;
        }
        // A single gentle trend, never a per-slice inverse compressor.
        // Regularize the power slope over 300 ms. Leave brief attacks flat.
        let mut gain = measured(dry, wet);
        let mut slope = 0.;
        if center > 0.150 {
            slope = shift / (variance + 0.30_f64.powi(2));
            // Ease back up to 0.31 dB when the tail gained relative weight.
            gain *= 1. - (-shift * 0.16).clamp(0., 0.035);
        }
        Some(Profile {
            center,
            slope,
            gain,
        })
    }
}

struct Profile {
    center: f64,
    slope: f64,
    gain: f64,
}

impl Profile {
    fn level(&self, t: f64) -> f64 {
        let tilt = (1. + self.slope * (t - self.center)).clamp(0.5, 1.4);
        (self.gain * tilt.sqrt()).clamp(self.gain.min(1.), 3.981_072)
    }
}

pub(super) struct Memory {
    first: [f32; 2],
    slices: [[f32; 2]; SLICES],
    matched: Option<Profile>,
    available: usize,
    index: usize,
    moments: Moments,
    power: [f64; 2],
    rate: u32,
    elapsed: u32,
    used: u32,
    span: u32,
    peak: f32,
    target: Option<f64>,
}

impl Memory {
    pub(super) fn new(rate: u32) -> Self {
        Self {
            first: [0.; 2],
            slices: [[0.; 2]; SLICES],
            matched: None,
            available: 0,
            index: 0,
            moments: Moments::default(),
            power: [0.; 2],
            rate,
            elapsed: 0,
            used: 0,
            span: (rate + 4000) / 8000,
            peak: 0.,
            target: None,
        }
    }

    pub(super) fn finish(&mut self, remember: bool) {
        self.matched = if remember && self.index < SLICES {
            self.moments.profile(self.elapsed)
        } else {
            None
        };
        self.available = self.index;
        self.index = 0;
        self.moments = Moments::default();
        self.power = [0.; 2];
        self.elapsed = 0;
        self.used = 0;
        self.span = (self.rate + 4000) / 8000;
        self.peak = 0.;
        self.target = None;
    }

    // The initial polarity and stereo balance help distinguish unrelated
    // attacks with similar total energy, even before the first slice ends.
    pub(super) fn begin(&mut self, frame: [f32; 2]) {
        if frame
            .into_iter()
            .zip(self.first)
            .any(|(a, b)| (a - b).abs() > 1e-6 + 0.01 * a.abs().max(b.abs()))
        {
            self.matched = None;
        }
        self.first = frame;
    }

    pub(super) fn attack(&self) -> bool {
        self.target.is_some() && self.elapsed < self.rate / 500
    }

    #[inline]
    pub(super) fn push(&mut self, dry: f64, wet: f64, peak: f32, decay: f32) -> Option<f64> {
        if self.index == SLICES {
            return None;
        }
        self.power[0] += dry;
        self.power[1] += wet;
        self.peak = peak.max(self.peak * decay);
        self.used += 1;
        if self.used == self.span {
            self.advance();
        }
        self.target
    }

    fn advance(&mut self) {
        let t = (f64::from(self.elapsed) + 0.5 * f64::from(self.span)) / f64::from(self.rate);
        self.elapsed += self.span;
        let power = std::mem::take(&mut self.power);
        self.moments.add(t, power);
        let signature = power.map(|x| x as f32);
        let prior = std::mem::replace(&mut self.slices[self.index], signature);
        // Both the performance and its compression must still agree.
        // Drop the match for the rest of the event at the first divergence.
        if self.index >= self.available
            || !prior
                .into_iter()
                .zip(signature)
                .all(|(a, b)| a.min(b) + 1e-10 >= MATCH * a.max(b))
        {
            self.matched = None;
        }
        self.target = self.matched.as_ref().map(|p| {
            let headroom = (REPEAT_MARGIN / self.peak.max(1e-8)).max(1.);
            p.level(t).min(f64::from(headroom))
        });
        self.index += 1;
        self.used = 0;
        // Resolve the first 0.125 ms, then widen up to 16 ms. One bounded
        // update per slice. Continuous input ages out in about three seconds.
        if self.index > 1 {
            self.span = (self.span * 2).min((self.rate * 16 + 500) / 1000);
        }
    }
}
