//! Headless Envelope Follower specification and zero-allocation RT detector.
use super::{
    modulation::{LfoPolarity, ModSourceId},
    track::TrackId,
};

pub const MAX_ENV_FOLLOWERS: usize = 32;
pub const MAX_TRACK_ENVS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EnvInputSource {
    #[default]
    SelfTrack,
    Drums,
    Track(TrackId),
}

impl EnvInputSource {
    pub fn key(self) -> String {
        match self {
            Self::SelfTrack => "self".into(),
            Self::Drums => "drums".into(),
            Self::Track(id) => format!("track:{}", id.0),
        }
    }

    pub fn parse(token: &str) -> Self {
        let t = token.trim().to_ascii_lowercase();
        if t == "drums" {
            Self::Drums
        } else if let Some(rest) = t.strip_prefix("track:")
            && let Ok(id) = rest.parse::<u32>()
        {
            Self::Track(TrackId(id))
        } else {
            Self::SelfTrack
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnvFollowerSpec {
    pub id: ModSourceId,
    pub name: String,
    /// Track whose FX strip owns this modulator by default (drives `SelfTrack` + live telemetry).
    pub owner: TrackId,
    pub input: EnvInputSource,
    /// Input gain multiplier `0.1..=4.0` (1.0 = 100%).
    pub gain: f32,
    /// Attack smoothing `0.5..=500.0` ms.
    pub rise_ms: f32,
    /// Release smoothing `5.0..=2000.0` ms.
    pub fall_ms: f32,
    pub polarity: LfoPolarity,
    pub enabled: bool,
}

impl EnvFollowerSpec {
    pub const MIN_GAIN: f32 = 0.1;
    pub const MAX_GAIN: f32 = 4.0;
    pub const MIN_RISE_MS: f32 = 0.5;
    pub const MAX_RISE_MS: f32 = 500.0;
    pub const MIN_FALL_MS: f32 = 5.0;
    pub const MAX_FALL_MS: f32 = 2000.0;

    pub fn new(id: ModSourceId, name: impl Into<String>, owner: TrackId) -> Self {
        Self {
            id,
            name: name.into(),
            owner,
            input: EnvInputSource::SelfTrack,
            gain: 1.0,
            rise_ms: 12.0,
            fall_ms: 150.0,
            polarity: LfoPolarity::Unipolar,
            enabled: true,
        }
    }

    pub fn compile_with_input(&self, input: EnvInputSource) -> CompiledEnvFollower {
        CompiledEnvFollower {
            id: self.id,
            input,
            gain: self.gain.clamp(Self::MIN_GAIN, Self::MAX_GAIN),
            rise_ms: self.rise_ms.clamp(Self::MIN_RISE_MS, Self::MAX_RISE_MS),
            fall_ms: self.fall_ms.clamp(Self::MIN_FALL_MS, Self::MAX_FALL_MS),
            polarity: self.polarity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CompiledEnvFollower {
    pub id: ModSourceId,
    pub input: EnvInputSource,
    pub gain: f32,
    pub rise_ms: f32,
    pub fall_ms: f32,
    pub polarity: LfoPolarity,
}

/// Sample-accurate exponential peak-envelope follower with zero heap allocations.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnvDetector {
    pub level: f32,
}

impl EnvDetector {
    #[inline]
    pub fn process_block(
        &mut self,
        frames: &[[f32; 2]],
        sample_rate: u32,
        gain: f32,
        rise_ms: f32,
        fall_ms: f32,
    ) -> (f32, f32) {
        if frames.is_empty() {
            return (self.level, 0.0);
        }
        let sr = sample_rate.max(8_000) as f32;
        let atk = (-1.0 / (rise_ms.clamp(0.5, 500.0) * 0.001 * sr)).exp();
        let rel = (-1.0 / (fall_ms.clamp(5.0, 2000.0) * 0.001 * sr)).exp();
        let g = gain.clamp(0.05, 4.0);
        let mut raw_peak = 0.0_f32;
        for frame in frames {
            let peak = frame[0].abs().max(frame[1].abs());
            let peak = if peak.is_finite() { peak } else { 0. };
            raw_peak = raw_peak.max(peak);
            let scaled = (peak * g).clamp(0.0, 1.0);
            let coeff = if scaled > self.level { atk } else { rel };
            self.level = scaled + (self.level - scaled) * coeff;
            if scaled == 0. && self.level < 1e-6 {
                self.level = 0.;
            }
        }
        (self.level.clamp(0.0, 1.0), (raw_peak * g).clamp(0.0, 1.0))
    }
}

/// Fixed-capacity stack lookup table mapping `ModSourceId -> 0.0..=1.0` envelope level per block.
#[derive(Debug, Clone, Copy, Default)]
pub struct EnvLevelMap {
    entries: [(u32, f32); MAX_TRACK_ENVS],
    len: usize,
}

impl EnvLevelMap {
    pub const EMPTY: Self = Self {
        entries: [(0, 0.0); MAX_TRACK_ENVS],
        len: 0,
    };

    #[inline]
    pub fn set(&mut self, id: ModSourceId, level: f32) {
        let clamped = if level.is_finite() {
            level.clamp(0.0, 1.0)
        } else {
            0.0
        };
        for slot in &mut self.entries[..self.len] {
            if slot.0 == id.0 {
                slot.1 = clamped;
                return;
            }
        }
        if self.len < MAX_TRACK_ENVS {
            self.entries[self.len] = (id.0, clamped);
            self.len += 1;
        }
    }

    #[inline]
    pub fn get(&self, id: ModSourceId) -> f32 {
        for &(k, v) in &self.entries[..self.len] {
            if k == id.0 {
                return v;
            }
        }
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detector_tracks_attack_rise_and_release_fall_smoothly() {
        let mut det = EnvDetector::default();
        let loud = [[0.6, -0.6]; 256];
        let (after_atk, raw_peak) = det.process_block(&loud, 48_000, 1.0, 5.0, 150.0);
        assert!((raw_peak - 0.6).abs() < 1e-5);
        assert!(after_atk > 0.35 && after_atk <= 0.61);

        let silent = [[0.0, 0.0]; 512];
        let (after_rel, peak_silent) = det.process_block(&silent, 48_000, 1.0, 5.0, 80.0);
        assert_eq!(peak_silent, 0.0);
        assert!(after_rel < after_atk);
        assert!(after_rel > 0.05);
    }

    #[test]
    fn env_input_source_round_trips_serialization_keys() {
        for src in [
            EnvInputSource::SelfTrack,
            EnvInputSource::Drums,
            EnvInputSource::Track(TrackId(42)),
        ] {
            assert_eq!(EnvInputSource::parse(&src.key()), src);
        }
    }
}

#[test]
fn envelope_survives_empty_callbacks_and_invalid_samples() {
    let mut env = EnvDetector::default();
    let initial = env.process_block(&[[0.5, 0.]; 100], 48000, 1., 1., 120.).0;
    assert!(initial > 0.4);
    assert_eq!(env.process_block(&[], 48000, 1., 1., 120.), (initial, 0.));
    let (next, peak) = env.process_block(&[[f32::NAN; 2]], 48000, 1., 1., 120.);
    assert!(next < initial && next > 0.);
    assert_eq!(peak, 0.);
}
