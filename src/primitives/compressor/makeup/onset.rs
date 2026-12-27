//! Causal makeup estimate until the first full momentary window.
//! Use the existing K filters. No extra lookahead or audio storage.
use super::{DRY_GATE, PEAK_MARGIN, StereoFrame, WET_GATE};

pub(super) struct Onset {
    step: u32,
    rearm: u32,
    duration: u32,
    ms_per_sample: f64,
    decay: f32,
    smooth: f64,
    quick: f64,
    pub(super) repeats: bool,
    memory: super::repeat::Memory,
    current: Event,
    previous: Prior,
    estimate: Estimate,
}

#[derive(Default)]
struct Prior {
    energy: [[f64; 2]; 4],
    gain: f64,
}

#[derive(Default)]
struct Event {
    age: u32,
    quiet: u32,
    tick: u32,
    dry: f64,
    wet: f64,
    recent_peak: f32,
    peak: f32,
    key_peak: f32,
    energy: [[f64; 2]; 4],
    similarity: f64,
    target: f64,
}

#[derive(Default)]
struct Estimate {
    threshold: f32,
    slope: f32,
    limit: f32,
}

impl Onset {
    pub(super) fn new(rate: u32) -> Self {
        let seconds = 1. / f64::from(rate);
        Self {
            step: (rate + 1000) / 2000,
            rearm: (rate * 150 + 500) / 1000,
            duration: (rate * 400 + 500) / 1000,
            ms_per_sample: seconds * 1000.,
            decay: (-seconds / 0.180).exp() as f32,
            smooth: -(-seconds / 0.00085).exp_m1(),
            quick: -(-seconds / 0.00025).exp_m1(),
            repeats: false,
            memory: super::repeat::Memory::new(rate),
            current: Event::default(),
            previous: Prior::default(),
            estimate: Estimate::default(),
        }
    }

    // Estimate half of the static reduction at the observed crest, bounded
    // by Range and 6 dB. Back off for attacks slower than the initial estimate.
    pub(super) fn configure(&mut self, threshold: f32, ratio: f32, range: f32, attack: f32) {
        self.estimate = Estimate {
            threshold: 10f32.powf(threshold / 20.),
            slope: 0.5 * (1. - ratio.recip()) * (4. / attack.max(4.)),
            limit: 10f32.powf(range.min(12.) / 40.),
        };
    }

    pub(super) fn speed(&self) -> f64 {
        if self.repeats && self.memory.attack() {
            self.quick
        } else {
            self.smooth
        }
    }

    pub(super) fn reset(&mut self) {
        self.memory.finish(false);
        self.current = Event::default();
        self.previous = Prior::default();
    }

    #[inline]
    pub(super) fn push(
        &mut self,
        dry: StereoFrame,
        wet: StereoFrame,
        key: StereoFrame,
        dry_power: f64,
        wet_power: f64,
    ) -> Option<f64> {
        let s = &mut self.current;
        let peak = dry[0].abs().max(dry[1].abs());
        // Hysteresis keeps zero crossings and low-level tails within the same hit.
        if s.age == 0 {
            if peak < 0.002 {
                return Some(1.);
            }
            if self.repeats {
                self.memory.begin(dry);
            }
            s.target = 1.;
        }
        if peak < 0.0005 {
            s.quiet += 1;
            if s.quiet >= self.rearm {
                if self.repeats {
                    self.memory.finish(true);
                }
                self.previous = Prior {
                    energy: s.energy,
                    gain: measured(s.dry, s.wet).min(headroom(s.peak)),
                };
                self.current = Event::default();
                return Some(1.);
            }
        } else {
            s.quiet = 0;
        }
        let repeat = if self.repeats {
            self.memory.push(
                dry_power,
                wet_power,
                wet[0].abs().max(wet[1].abs()),
                self.decay,
            )
        } else {
            None
        };
        if s.age >= self.duration {
            return repeat;
        }
        s.age += 1;
        s.key_peak = s.key_peak.max(key[0].abs()).max(key[1].abs());
        s.dry += dry_power;
        s.wet += wet_power;
        s.recent_peak = (s.recent_peak * self.decay)
            .max(wet[0].abs())
            .max(wet[1].abs());
        s.peak = s.peak.max(s.recent_peak);
        s.tick += 1;
        if s.tick == self.step {
            s.tick = 0;
            let n = f64::from(s.age);
            if s.dry > f64::from(DRY_GATE) * n && s.wet > f64::from(WET_GATE) * n {
                // Compare both input and return again as the hit unfolds.
                // Two hits can start alike but have very different bodies.
                if let Some(i) = [4, 16, 40, 100]
                    .iter()
                    .position(|&k| s.age == k * self.step)
                {
                    let mut weight = if i == 0 { 1. } else { s.similarity };
                    s.energy[i] = [s.dry, s.wet];
                    for (a, b) in s.energy[i].into_iter().zip(self.previous.energy[i]) {
                        // 6 dB of difference leaves at most ~6% of the prior.
                        weight = weight.min((a.min(b) / a.max(b)).powi(2));
                    }
                    s.similarity = weight;
                }
                let ms = n * self.ms_per_sample;
                let e = &self.estimate;
                let energy = measured(s.dry, s.wet);
                // As the estimate settles, hand off to integrated energy, not
                // instantaneous attenuation. This keeps the detector's attack.
                let mut gain = energy;
                if ms < 56. && e.threshold > 0. {
                    let base = (s.key_peak / e.threshold)
                        .max(1.)
                        .powf(e.slope)
                        .min(e.limit);
                    gain += (f64::from(base) - gain) * ((56. - ms) / 40.).min(1.);
                }
                let memory = if e.slope == 0. || e.limit <= 1. {
                    0.
                } else {
                    s.similarity * ((200. - ms) / 120.).clamp(0., 1.)
                };
                s.target =
                    (gain + memory * (self.previous.gain - gain)).min(headroom(s.recent_peak));
            }
        }
        repeat.or(Some(s.target))
    }
}

pub(super) fn measured(dry: f64, wet: f64) -> f64 {
    (dry / wet.max(1e-12)).sqrt().clamp(0.501_187, 3.981_072)
}

fn headroom(peak: f32) -> f64 {
    f64::from((PEAK_MARGIN / peak.max(1e-8)).max(1.))
}
