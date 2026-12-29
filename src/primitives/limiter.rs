//! Stereo lookahead limiter with sample and optional 8× true-peak detection.
//! Zero RT allocations; preallocated ring buffer and Gain Reduction meter.
mod true_peak;
use super::{
    ParameterId, ParameterSpec, Primitive, PrimitiveError, PrimitiveInfo, ProcessSpec,
    SignalProperty, StereoFrame,
};

pub const GAIN: ParameterId = ParameterId(0);
pub const CEILING: ParameterId = ParameterId(1);
pub const RELEASE: ParameterId = ParameterId(2);
pub const LOOKAHEAD: ParameterId = ParameterId(3);
pub const TRUE_PEAK: ParameterId = ParameterId(4);

/// Supports up to 6 ms at 192 kHz (~1152 frames) with fixed heap headroom prepared off the RT thread.
const MAX_LOOKAHEAD: usize = 2048;

// A maximum tree keeps work logarithmic even at 192 kHz. The entire
// history remains available when lookahead changes during playback.
struct PeakWindow(Box<[f32; MAX_LOOKAHEAD * 2]>);
impl PeakWindow {
    fn push(&mut self, pos: usize, x: f32) {
        let mut i = MAX_LOOKAHEAD + pos;
        self.0[i] = x;
        while i > 1 {
            i /= 2;
            let m = self.0[i * 2].max(self.0[i * 2 + 1]);
            if self.0[i] == m {
                break;
            }
            self.0[i] = m;
        }
    }
    fn range(&self, start: usize, end: usize) -> f32 {
        let (mut a, mut b) = (MAX_LOOKAHEAD + start, MAX_LOOKAHEAD + end);
        let mut m = 0f32;
        while a < b {
            if a % 2 == 1 {
                m = m.max(self.0[a]);
                a += 1;
            }
            if b % 2 == 1 {
                b -= 1;
                m = m.max(self.0[b]);
            }
            a /= 2;
            b /= 2;
        }
        m
    }
    fn max(&self, end: usize, len: usize) -> f32 {
        if end >= len {
            self.range(end - len, end)
        } else {
            self.range(0, end)
                .max(self.range(MAX_LOOKAHEAD + end - len, MAX_LOOKAHEAD))
        }
    }
}

const PARAMETERS: [ParameterSpec; 5] = [
    ParameterSpec {
        id: GAIN,
        key: "gain",
        name: "Gain",
        unit: "dB",
        min: -24.0,
        max: 24.0,
        default: 0.0,
    },
    ParameterSpec {
        id: CEILING,
        key: "ceiling",
        name: "Ceiling",
        unit: "dB",
        min: -24.0,
        max: 0.0,
        default: -0.3,
    },
    ParameterSpec {
        id: RELEASE,
        key: "release",
        name: "Release",
        unit: "ms",
        min: 1.0,
        max: 1000.0,
        default: 100.0,
    },
    ParameterSpec {
        id: LOOKAHEAD,
        key: "lookahead",
        name: "Lookahead",
        unit: "type",
        min: 0.0,
        max: 2.0,
        default: 1.0,
    },
    ParameterSpec {
        id: TRUE_PEAK,
        key: "true_peak",
        name: "True Peak",
        unit: "mode",
        min: 0.0,
        max: 1.0,
        default: 0.0,
    },
];

static INFO: PrimitiveInfo = PrimitiveInfo {
    id: "elevate.dynamics.limiter",
    name: "Limiter",
    properties: &[SignalProperty::Amplitude],
    parameters: &PARAMETERS,
};

pub struct Limiter {
    sample_rate: f32,
    gain_db: f32,
    ceiling_db: f32,
    release_ms: f32,
    lookahead_mode: u8,
    true_peak: bool,
    interpolator: true_peak::Interpolator,
    v2: bool,
    v3: bool,
    bypassed: bool,
    // Preallocated ring buffer for lookahead
    delay: Box<[StereoFrame; MAX_LOOKAHEAD]>,
    peaks: PeakWindow,
    write_pos: usize,
    // Flush the entire ring, including slots that a longer lookahead could expose.
    pending: usize,
    env_gain: f32,
    last_gr_db: f32,
}

impl Limiter {
    pub const INFO: &'static PrimitiveInfo = &INFO;

    pub fn new(spec: ProcessSpec) -> Self {
        Self {
            sample_rate: spec.sample_rate().max(8_000.0) as f32,
            gain_db: 0.0,
            ceiling_db: -0.3,
            release_ms: 100.0,
            lookahead_mode: 1, // 3.0 ms default like Ableton
            true_peak: false,
            interpolator: true_peak::Interpolator::new(spec.sample_rate().max(8_000.) as f32),
            v2: false,
            v3: false,
            bypassed: false,
            delay: Box::new([[0.0; 2]; MAX_LOOKAHEAD]),
            peaks: PeakWindow(Box::new([0.; MAX_LOOKAHEAD * 2])),
            write_pos: 0,
            pending: 0,
            env_gain: 1.0,
            last_gr_db: 0.0,
        }
    }

    fn reduction_db(min_gain: f32) -> f32 {
        if min_gain >= 0.9999 {
            0.0
        } else {
            (-20.0 * min_gain.max(1e-6).log10()).max(0.0)
        }
    }

    fn lookahead_samples(&self) -> usize {
        let ms = match self.lookahead_mode {
            0 => 1.5,
            2 => 6.0,
            _ => 3.0,
        };
        ((self.sample_rate * ms * 0.001).round() as usize).clamp(1, MAX_LOOKAHEAD - 1)
    }
}

impl Primitive for Limiter {
    fn set_v2(&mut self, active: bool) {
        self.v2 = active;
    }
    fn set_v3(&mut self, active: bool) {
        self.v3 = active;
    }

    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }

    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError> {
        Ok(match parameter {
            GAIN => self.gain_db,
            CEILING => self.ceiling_db,
            RELEASE => self.release_ms,
            LOOKAHEAD => f32::from(self.lookahead_mode),
            TRUE_PEAK => f32::from(self.true_peak),
            _ => return Err(PrimitiveError::UnknownParameter(parameter)),
        })
    }

    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), PrimitiveError> {
        let spec = PARAMETERS
            .iter()
            .find(|p| p.id == parameter)
            .ok_or(PrimitiveError::UnknownParameter(parameter))?;
        spec.validate(value)?;
        match parameter {
            GAIN => self.gain_db = value,
            CEILING => self.ceiling_db = value,
            RELEASE => self.release_ms = value,
            LOOKAHEAD => self.lookahead_mode = value.round().clamp(0.0, 2.0) as u8,
            TRUE_PEAK => self.true_peak = value >= 0.5,
            _ => unreachable!(),
        }
        Ok(())
    }

    fn prepare(&mut self, specification: ProcessSpec) {
        self.sample_rate = specification.sample_rate().max(8_000.0) as f32;
        self.interpolator = true_peak::Interpolator::new(self.sample_rate);
        self.reset();
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        if self.bypassed || frames.is_empty() {
            self.last_gr_db = 0.0;
            return;
        }
        let true_peak = self.v3 && self.true_peak;
        self.pending = if frames.iter().any(|[l, r]| (l.to_bits() | r.to_bits()) != 0) {
            MAX_LOOKAHEAD + if true_peak { true_peak::MAX_TAPS } else { 0 }
        } else {
            self.pending.saturating_sub(frames.len())
        };
        let sr = self.sample_rate.max(8_000.0);
        let in_gain = 10.0_f32.powf(self.gain_db / 20.0);
        let ceiling = 10.0_f32.powf(self.ceiling_db / 20.0).max(1e-4);
        let lookahead = self.lookahead_samples();
        let attack_coeff = if true_peak {
            // The FIR has already used part of the preview. Shorten the
            // control ramp, never the program delay, when true peak is on.
            let lead = lookahead.saturating_sub(self.interpolator.latency());
            (-1.0 / (lead as f32 * 0.125).max(0.1)).exp()
        } else {
            (-1.0 / (lookahead as f32 * if self.v2 { 0.145 } else { 0.25 }).max(1.0)).exp()
        };
        let release_coeff = (-1.0 / (self.release_ms.max(1.0) * 0.001 * sr)).exp();

        let mut min_gain = 1.0_f32;
        for frame in frames.iter_mut() {
            let driven = [frame[0] * in_gain, frame[1] * in_gain];
            let peak = driven[0].abs().max(driven[1].abs());

            self.delay[self.write_pos] = driven;
            // Inter-sample estimates enter the window when available and
            // stay through the output interval. Allow 0.3 dB for residual
            // reconstruction error and changing gain near the ceiling.
            let peak = if true_peak {
                peak.max(self.interpolator.peak(&self.delay, self.write_pos)) * 1.035_142_2
            } else {
                peak
            };
            self.peaks.push(self.write_pos, peak);
            // Hold through the delayed peak instead of starting release one sample early.
            let win_peak = self.peaks.max(
                self.write_pos + 1,
                lookahead + usize::from(self.v2 || true_peak),
            );

            let read_pos = (self.write_pos + MAX_LOOKAHEAD - lookahead) % MAX_LOOKAHEAD;
            let delayed = self.delay[read_pos];
            self.write_pos = (self.write_pos + 1) % MAX_LOOKAHEAD;

            let target_gain = if win_peak > ceiling {
                ceiling / win_peak
            } else {
                1.0
            };
            let coeff = if target_gain < self.env_gain {
                attack_coeff
            } else {
                release_coeff
            };
            self.env_gain = target_gain + (self.env_gain - target_gain) * coeff;

            let delayed_peak = delayed[0].abs().max(delayed[1].abs());
            let instant_gain = if delayed_peak > ceiling {
                ceiling / delayed_peak
            } else {
                1.0
            };
            let applied = self.env_gain.min(instant_gain).min(1.0);
            self.env_gain = applied;
            min_gain = min_gain.min(applied);

            frame[0] = (delayed[0] * applied).clamp(-ceiling, ceiling);
            frame[1] = (delayed[1] * applied).clamp(-ceiling, ceiling);
        }
        self.last_gr_db = Self::reduction_db(min_gain);
    }

    fn process_silence(&mut self, frames: usize) -> bool {
        if self.pending != 0 || self.bypassed || frames == 0 {
            return false;
        }
        // With no buffered peaks only the release still moves. Keep its exact
        // recurrence and report the first (largest) reduction of this block.
        let coeff = (-1.0 / (self.release_ms.max(1.) * 0.001 * self.sample_rate)).exp();
        let first = 1. + (self.env_gain - 1.) * coeff;
        self.env_gain = first;
        for _ in 1..frames {
            let next = 1. + (self.env_gain - 1.) * coeff;
            if next == self.env_gain {
                break;
            }
            self.env_gain = next;
        }
        self.write_pos = (self.write_pos + frames) % MAX_LOOKAHEAD;
        self.last_gr_db = Self::reduction_db(first);
        true
    }

    fn gain_reduction_db(&self) -> f32 {
        self.last_gr_db
    }

    fn reset(&mut self) {
        self.delay.fill([0.0; 2]);
        self.peaks.0.fill(0.0);
        self.write_pos = 0;
        self.pending = 0;
        self.env_gain = 1.0;
        self.last_gr_db = 0.0;
    }

    fn is_bypassed(&self) -> bool {
        self.bypassed
    }

    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn true_peak_catches_inter_sample_overs_without_changing_latency() {
        for sr in [8000., 44100., 48000., 96000., 192000.] {
            for mode in 0..=2 {
                let mut lim = Limiter::new(ProcessSpec::new(sr).unwrap());
                lim.set_v2(true);
                lim.set_parameter(LOOKAHEAD, mode as f32).unwrap();
                lim.set_parameter(CEILING, -6.).unwrap();
                let delay = lim.lookahead_samples();
                let ceiling = 10f32.powf(-6. / 20.);
                // A tone at fs/4 sampled halfway between extrema has
                // continuous peaks sqrt(2) times those at sample instants.
                let dry: Vec<_> = (0..4096)
                    .map(|n| {
                        let x = if n % 4 < 2 { 0.96 } else { -0.96 };
                        [x, x * -0.25]
                    })
                    .collect();
                let mut sample = dry.clone();
                lim.process(&mut sample);
                assert!(sample[3000][0].abs() > 0.97 * ceiling);
                lim.reset();
                lim.set_parameter(TRUE_PEAK, 1.).unwrap();
                let mut legacy = dry.clone();
                lim.process(&mut legacy);
                assert_eq!(legacy, sample, "V2 must ignore the hidden V3 control");
                lim.reset();
                lim.set_v3(true);
                let mut tp = dry.clone();
                for block in tp.chunks_mut(53) {
                    lim.process(block);
                }
                assert!(tp[..delay].iter().all(|x| *x == [0.; 2]));
                assert!(tp[delay][0] > 0.);
                // The sqrt(2) relationship applies to the stationary wave,
                // not the discontinuity where the burst starts.
                for [l, r] in &tp[delay + 24..] {
                    assert!(
                        l.abs() * std::f32::consts::SQRT_2 <= ceiling + 0.0001,
                        "sr={sr} mode={mode} l={l}"
                    );
                    assert_eq!(*r, l * -0.25);
                }
                lim.reset();
                let mut single = dry;
                lim.process(&mut single);
                assert_eq!(single, tp);
            }
        }
    }

    #[test]
    fn true_peak_leaves_small_signals_untouched() {
        let mut lim = Limiter::new(ProcessSpec::new(48000.).unwrap());
        lim.set_v2(true);
        lim.set_v3(true);
        lim.set_parameter(TRUE_PEAK, 1.).unwrap();
        let mut frames = [[0.; 2]; 4096];
        frames[2000] = [0.025, 0.2];
        let dry = frames;
        lim.process(&mut frames);
        assert_eq!(&frames[144..], &dry[..4096 - 144]);
    }

    #[test]
    fn limiter_enforces_ceiling_and_reports_gain_reduction() {
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut lim = Limiter::new(spec);
        lim.set_parameter(GAIN, 12.0).unwrap();
        lim.set_parameter(CEILING, -1.0).unwrap();
        let ceiling_lin = 10.0_f32.powf(-1.0 / 20.0);

        let mut audio: Vec<StereoFrame> = (0..4096)
            .map(|i| {
                let s = (i as f32 * 0.1).sin() * 0.7;
                [s, -s]
            })
            .collect();
        lim.process(&mut audio);
        assert!(
            audio
                .iter()
                .flatten()
                .all(|&s| s.abs() <= ceiling_lin + 1e-4),
            "limiter must not exceed the ceiling"
        );
        assert!(
            lim.gain_reduction_db() > 6.0,
            "expected GR > 6 dB, got {:.2}",
            lim.gain_reduction_db()
        );
    }
}
