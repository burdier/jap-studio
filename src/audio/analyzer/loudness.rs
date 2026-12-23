//! Stereo EBU R128 / ITU-R BS.1770-4 metering via `ebur128` (4× True Peak + M/S/I LUFS + LRA).
use ebur128::{EbuR128, Mode};
use elevate::StereoFrame;
use std::time::{Duration, Instant};

const MOMENTARY: Duration = Duration::from_millis(400);
const SHORT_TERM: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MasterTelemetry {
    pub peak: [f32; 2],
    pub rms: [f32; 2],
    pub true_peak_hold: [f32; 2],
    pub momentary: Option<f64>,
    pub short_term: Option<f64>,
    pub integrated: Option<f64>,
    pub lra: Option<f64>,
}

pub(crate) struct Loudness {
    ebu: EbuR128,
    rate: u32,
    peak: [f32; 2],
    rms: [f32; 2],
    decay_per_frame: f32,
    hold: [f32; 2],
    clip: f32,
    clip_frames_left: u32,
    silent_frames: u32,
    // Updated by the meter consumer, never in the device callback.
    last_block: Option<Instant>,
}

impl Loudness {
    pub fn new(rate: u32) -> Self {
        let safe_rate = rate.max(8_000);
        let mode = Mode::M | Mode::S | Mode::I | Mode::LRA | Mode::TRUE_PEAK | Mode::SAMPLE_PEAK;
        let ebu = EbuR128::new(2, safe_rate, mode).expect("valid stereo EbuR128");
        Self {
            ebu,
            rate: safe_rate,
            peak: [0.0; 2],
            rms: [0.0; 2],
            decay_per_frame: 1.0 / (safe_rate as f32 * 0.35),
            hold: [0.; 2],
            clip: 0.,
            clip_frames_left: 0,
            silent_frames: 0,
            last_block: None,
        }
    }

    pub fn push(&mut self, frame: StereoFrame) {
        self.push_block(&[frame]);
    }

    pub fn push_block(&mut self, frames: &[StereoFrame]) {
        if frames.is_empty() {
            return;
        }
        let mut interleaved = [0.0_f32; 512];
        let mut offset = 0;
        while offset < frames.len() {
            let chunk_frames = (frames.len() - offset).min(256);
            let mut sq = [0.0_f32; 2];
            for (i, frame) in frames[offset..offset + chunk_frames].iter().enumerate() {
                let l = if frame[0].is_finite() { frame[0] } else { 0.0 };
                let r = if frame[1].is_finite() { frame[1] } else { 0.0 };
                interleaved[i * 2] = l;
                interleaved[i * 2 + 1] = r;
                sq[0] += l * l;
                sq[1] += r * r;
            }
            let _ = self.ebu.add_frames_f32(&interleaved[..chunk_frames * 2]);
            let decay = (1.0 - self.decay_per_frame * chunk_frames as f32).max(0.0);
            let mut highest = 0f32;
            for ch in 0..2 {
                let block_tp = self.ebu.prev_true_peak(ch as u32).unwrap_or(0.0) as f32;
                let block_rms = (sq[ch] / chunk_frames as f32).sqrt();
                self.hold[ch] = self.hold[ch].max(block_tp);
                highest = highest.max(block_tp);
                self.peak[ch] = block_tp.max(self.peak[ch] * decay);
                self.rms[ch] = block_rms.max(self.rms[ch] * decay);
            }
            self.silent_frames = if sq == [0.; 2] {
                self.silent_frames.saturating_add(chunk_frames as u32)
            } else {
                0
            };
            // A one-sample overshoot can fall between two UI repaints.
            if highest >= 1.0 {
                self.clip = highest;
                self.clip_frames_left = self.rate / 4;
            } else {
                self.clip_frames_left = self.clip_frames_left.saturating_sub(chunk_frames as u32);
            }
            offset += chunk_frames;
        }
        // Inactivity starts once the whole block is available to readers.
        // A slow true-peak scan is not a gap in the incoming signal.
        self.last_block = Some(Instant::now());
    }

    pub fn reset_peaks(&mut self) {
        // An EBU reset would also erase integrated loudness, LRA and both time windows.
        self.hold = [0.; 2];
        self.peak = [0.; 2];
        self.clip_frames_left = 0;
    }

    fn quiet_for(&self) -> Duration {
        let Some(last) = self.last_block else {
            return Duration::MAX;
        };
        Duration::from_secs_f64(self.silent_frames as f64 / self.rate as f64)
            .saturating_add(last.elapsed())
    }

    /// Current true peak and maximum since the last explicit peak reset.
    pub fn transport_peaks(&self) -> (f32, f32) {
        let live = if self.quiet_for() >= MOMENTARY {
            0.
        } else if self.clip_frames_left > 0 {
            self.clip
        } else {
            self.peak[0].max(self.peak[1])
        };
        (live, self.hold[0].max(self.hold[1]))
    }

    pub fn levels(&self) -> [Option<f64>; 2] {
        let quiet = self.quiet_for();
        [
            if quiet < MOMENTARY {
                finite_lufs(self.ebu.loudness_momentary().ok())
            } else {
                None
            },
            if quiet < SHORT_TERM {
                finite_lufs(self.ebu.loudness_shortterm().ok())
            } else {
                None
            },
        ]
    }

    pub fn telemetry(&self) -> MasterTelemetry {
        let [momentary, short_term] = self.levels();
        let idle = self.quiet_for() >= MOMENTARY;
        MasterTelemetry {
            peak: if idle { [0.; 2] } else { self.peak },
            rms: if idle { [0.; 2] } else { self.rms },
            true_peak_hold: self.hold,
            momentary,
            short_term,
            integrated: finite_lufs(self.ebu.loudness_global().ok()),
            lra: self
                .ebu
                .loudness_range()
                .ok()
                .filter(|v| v.is_finite() && *v >= 0.0),
        }
    }

    #[allow(dead_code)]
    pub fn sample_rate(&self) -> u32 {
        self.rate
    }
}

fn finite_lufs(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite() && *v > -120.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(seconds: f32, level: f32) -> Vec<StereoFrame> {
        (0..(48_000. * seconds) as usize)
            .map(|i| {
                let sample = level * (std::f32::consts::TAU * i as f32 / 48.).sin();
                [sample * 0.5, sample]
            })
            .collect()
    }

    #[test]
    fn clip_flashes_then_returns_to_live_level_without_losing_history_or_lufs() {
        let mut meter = Loudness::new(48_000);
        let mut impulse = [[0., 0.]; 256];
        impulse[12][1] = 1.15;
        meter.push_block(&impulse);
        meter.push_block(&tone(0.05, 0.16));
        let (live, hold) = meter.transport_peaks();
        assert!(live >= 1. && hold >= 1.15);
        meter.push_block(&tone(3.5, 0.16));
        let (live, max) = meter.transport_peaks();
        assert!((0.15..0.17).contains(&live));
        assert_eq!(hold, max);
        let before = meter.telemetry();
        assert!(before.momentary.is_some() && before.integrated.is_some());
        meter.reset_peaks();
        let after = meter.telemetry();
        assert_eq!(after.true_peak_hold, [0., 0.]);
        assert_eq!(before.integrated, after.integrated);
        assert_eq!(before.momentary, after.momentary);
        assert_eq!(before.short_term, after.short_term);
        assert_eq!(before.lra, after.lra);
        meter.push_block(&tone(0.1, 0.25));
        assert!((0.24..0.26).contains(&meter.transport_peaks().1));
    }

    #[test]
    fn empty_delivery_does_not_refresh_an_idle_meter() {
        let mut meter = Loudness::new(48_000);
        meter.push_block(&tone(0.05, 0.5));
        let previous = Instant::now().checked_sub(Duration::from_secs(4));
        meter.last_block = previous;
        meter.push_block(&[]);
        assert_eq!(meter.last_block, previous);
        assert_eq!(meter.transport_peaks().0, 0.);
        meter.push_block(&tone(0.05, 0.5));
        assert!(meter.transport_peaks().0 > 0.49);
    }

    #[test]
    fn silence_and_missing_packets_expire_the_short_windows_but_keep_the_peak() {
        let mut meter = Loudness::new(48_000);
        meter.push_block(&tone(3.2, 0.5));
        let held = meter.transport_peaks().1;
        meter.push_block(&vec![[0.; 2]; 19_200]);
        assert_eq!(meter.transport_peaks(), (0., held));
        assert!(meter.levels()[0].is_none());
        assert!(meter.levels()[1].is_some());
        meter.push_block(&tone(0.5, 0.22));
        assert!(meter.levels()[0].is_some());
        let before = meter.telemetry();
        meter.last_block = Instant::now().checked_sub(Duration::from_secs(4));
        assert_eq!(meter.levels(), [None, None]);
        assert_eq!(meter.transport_peaks(), (0., held));
        assert_eq!(meter.telemetry().integrated, before.integrated);
        assert_eq!(meter.telemetry().true_peak_hold, before.true_peak_hold);
    }
}
