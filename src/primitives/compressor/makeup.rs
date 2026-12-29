//! Compare the delayed program and compressed return before Output and Dry/Wet.
//! Slow feed-forward matching preserves the dynamics inside each phrase.
mod onset;
mod repeat;
use super::StereoFrame;
use crate::primitives::loudness::{LoudnessWindow, Reading};

const DRY_GATE: f32 = 1.1725e-6; // −60 LUFS
const WET_GATE: f32 = 1.1725e-7; // −70 LUFS
const REST_MARGIN: f32 = 0.841_395; // −1.5 dBFS
const PEAK_MARGIN: f32 = 0.891_251; // −1 dBFS
const TRANSIENT_MARGIN: f32 = 0.944_061; // −0.5 dBFS

pub(super) struct Makeup {
    onset: onset::Onset,
    fast_start: bool,
    internal_key: bool,
    input: LoudnessWindow,
    output: LoudnessWindow,
    enabled: bool,
    target: f64,
    gain: f64,
    rise: f64,
    fall: f64,
    bypass: f64,
    period: u32,
    pending: u32,
}

impl Makeup {
    pub(super) fn new(sr: f32) -> Self {
        let rate = (sr.round() as u32).clamp(8_000, 384_000);
        let smooth = |seconds: f64| 1. - (-1. / (seconds * f64::from(rate))).exp();
        Self {
            onset: onset::Onset::new(rate),
            fast_start: false,
            internal_key: false,
            input: LoudnessWindow::new(rate),
            output: LoudnessWindow::new(rate),
            enabled: false,
            gain: 1.,
            target: 1.,
            rise: smooth(0.35),
            fall: smooth(0.10),
            bypass: smooth(0.006),
            period: (rate + 5) / 10,
            pending: 0,
        }
    }

    pub(super) fn set_fast_start(&mut self, active: bool) {
        if self.fast_start != active {
            self.fast_start = active;
            self.onset.reset();
        }
    }

    pub(super) fn fast_start(&self) -> bool {
        self.fast_start
    }

    pub(super) fn set_repeats(&mut self, enabled: bool) {
        if self.onset.repeats != enabled {
            self.onset.repeats = enabled;
            self.onset.reset();
        }
    }

    pub(super) fn repeats(&self) -> bool {
        self.onset.repeats
    }

    pub(super) fn prepare_onset(
        &mut self,
        internal: bool,
        threshold: f32,
        ratio: f32,
        range: f32,
        attack: f32,
    ) {
        // A separate key is often intentional ducking. Leave its attack
        // alone and keep the established long-window compensation.
        if self.internal_key != internal {
            self.onset.reset();
            self.internal_key = internal;
        }
        if internal {
            self.onset.configure(threshold, ratio, range, attack);
        }
    }

    pub(super) fn reset(&mut self) {
        self.onset.reset();
        self.input.reset();
        self.output.reset();
        self.gain = 1.;
        self.target = 1.;
        self.pending = 0;
    }

    pub(super) fn set_enabled(&mut self, enabled: bool) {
        if self.enabled != enabled {
            let gain = self.gain;
            self.reset();
            self.enabled = enabled;
            self.gain = gain;
        }
    }

    pub(super) fn silent(&self) -> bool {
        self.pending == 0 && self.gain == 1.
    }

    fn matching_gain(dry: Reading, wet: Reading) -> f64 {
        // Fill a momentary window first, then grow to a three-second
        // short-term window. Do not infer gain from silence or a muted send.
        if dry.blocks < 4 || dry.energy < DRY_GATE || wet.energy < WET_GATE {
            return 1.;
        }
        // Cancelling the LUFS offset and converting the LU difference to
        // linear amplitude gives sqrt(E_in / E_out). Limit to −6…+12 dB.
        let ratio = (dry.energy / wet.energy).sqrt();
        let headroom = (PEAK_MARGIN / wet.peak.max(1e-8)).max(1.);
        f64::from(ratio.clamp(0.501_187, 3.981_072).min(headroom))
    }

    #[inline]
    #[cfg(test)]
    fn process(&mut self, dry: StereoFrame, wet: StereoFrame) -> f32 {
        self.apply(dry, wet, dry)
    }

    #[inline]
    pub(super) fn apply(&mut self, dry: StereoFrame, wet: StereoFrame, key: StereoFrame) -> f32 {
        let mut early = None;
        if self.enabled {
            if dry == [0.; 2] && wet == [0.; 2] {
                if self.pending == 0 {
                    self.gain = 1.;
                    return 1.;
                }
                self.pending -= 1;
                if self.pending == 0 {
                    self.reset();
                    return 1.;
                }
            } else {
                self.pending = self.period * 30;
            }

            let (input, input_power) = self.input.push_with_power(dry);
            let (output, output_power) = self.output.push_with_power(wet);
            if self.fast_start && self.internal_key {
                early = self.onset.push(dry, wet, key, input_power, output_power);
            }
            if let (Some(input), Some(output)) = (input, output) {
                // Between phrases the next onset may arrive uncompressed.
                // After 500 ms of rest, retain only the boost that would fit
                // the recent dry peak, reserving at least a −6 dBFS entrance.
                let ceiling = if self.pending <= self.period * 25 {
                    f64::from((REST_MARGIN / input.peak.max(0.5)).max(1.))
                } else {
                    f64::INFINITY
                };
                self.target = Self::matching_gain(input, output).min(ceiling);
            }
        }

        let target = early.unwrap_or(self.target);
        let speed = if early.is_some() {
            self.onset.speed()
        } else if !self.enabled {
            self.bypass
        } else if self.target < self.gain {
            self.fall
        } else {
            self.rise
        };
        self.gain += speed * (target - self.gain);
        if (target - self.gain).abs() < 1e-7 {
            self.gain = target;
        }
        // A new peak between meter updates can exceed the old estimate.
        // Withdraw only the added boost on both channels together. Retain
        // this safer gain until the meter catches up on its next update.
        let peak = wet[0].abs().max(wet[1].abs());
        if self.gain > 1. && peak * self.gain as f32 > TRANSIENT_MARGIN {
            self.gain = f64::from((PEAK_MARGIN / peak).max(1.));
            self.target = self.target.min(self.gain);
        }
        self.gain as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enabled(sr: u32) -> Makeup {
        let mut makeup = Makeup::new(sr as f32);
        makeup.set_enabled(true);
        makeup
    }

    fn settle(m: &mut Makeup, amplitude: f32, factor: f32) -> f32 {
        let mut gain = 1.;
        for i in 0..(48_000 * 4) {
            let sample = amplitude * (std::f32::consts::TAU * (i % 48) as f32 / 48.).sin();
            gain = m.process([sample; 2], [sample * factor; 2]);
        }
        gain
    }

    #[test]
    fn gate_and_limits_keep_makeup_bounded() {
        let mut m = enabled(48_000);
        assert_eq!(settle(&mut m, 0.0001, 0.5), 1.);
        m.reset();
        assert_eq!(settle(&mut m, 0.2, 0.), 1.);
        m.reset();
        assert!((settle(&mut m, 0.1, 0.05) - 3.981).abs() < 0.001);
        m.reset();
        assert!((settle(&mut m, 0.1, 1.5) - 2. / 3.).abs() < 0.001);
    }

    #[test]
    fn stale_boost_cannot_push_a_fresh_transient_over_full_scale() {
        let mut m = enabled(48_000);
        assert!((settle(&mut m, 0.2, 0.5) - 2.).abs() < 0.001);
        let wet = [0.01, -0.8];
        let gain = m.process(wet, wet);
        assert!(gain >= 1. && gain * 0.8 < 0.945);
        assert_eq!(m.process([1.15, 0.1], [1.15, 0.1]), 1.);
        for _ in 0..144_000 {
            m.process([0.; 2], [0.; 2]);
        }
        assert!(m.silent());
        assert_eq!(m.process([0.2; 2], [0.1; 2]), 1.);
    }

    #[test]
    fn rests_retain_only_enough_boost_for_a_dry_entrance() {
        let mut m = enabled(48_000);
        assert!((settle(&mut m, 0.7, 0.5) - 2.).abs() < 0.001);
        for _ in 0..48_000 {
            m.process([0.; 2], [0.; 2]);
        }
        let gain = m.process([0.7; 2], [0.7; 2]);
        assert!(gain > 1.05 && gain * 0.7 < 0.86);
    }

    #[test]
    fn switching_off_slews_back_to_exact_unity() {
        let mut m = enabled(48_000);
        let before = settle(&mut m, 0.25, 0.5);
        m.set_enabled(false);
        let after = m.process([0.25; 2], [0.125; 2]);
        assert!(after < before && before - after < 0.005);
        for _ in 0..6000 {
            m.process([0.25; 2], [0.125; 2]);
        }
        assert!(m.silent());
        assert_eq!(m.process([0.25; 2], [0.125; 2]), 1.);
    }

    #[cfg(feature = "ui")]
    #[test]
    fn spectral_change_matches_ebu_instead_of_unweighted_rms() {
        use ebur128::{EbuR128, Mode};
        for sr in [44_100, 48_000, 96_000] {
            let mut m = enabled(sr);
            let mut dry_meter = EbuR128::new(2, sr, Mode::S).unwrap();
            let mut wet_meter = EbuR128::new(2, sr, Mode::S).unwrap();
            let mut gain = 1.;
            for _ in 0..4 {
                let dry: Vec<_> = (0..sr)
                    .map(|i| {
                        let phase = std::f32::consts::TAU * i as f32 / sr as f32;
                        [(50. * phase).sin() * 0.1, (6_000. * phase).sin() * 0.1]
                    })
                    .collect();
                let wet: Vec<_> = dry.iter().map(|&[l, r]| [l, r * 0.25]).collect();
                dry_meter.add_frames_f32(dry.as_flattened()).unwrap();
                wet_meter.add_frames_f32(wet.as_flattened()).unwrap();
                for (&a, &b) in dry.iter().zip(&wet) {
                    gain = m.process(a, b);
                }
            }
            let expected =
                dry_meter.loudness_shortterm().unwrap() - wet_meter.loudness_shortterm().unwrap();
            assert!(
                (20. * f64::from(gain).log10() - expected).abs() < 0.01,
                "{sr}: {gain} vs {expected} LU"
            );
        }
    }
}
