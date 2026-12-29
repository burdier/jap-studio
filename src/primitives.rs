use std::fmt;

pub mod amplitude;
pub mod compressor;
pub mod disperser;
pub mod echo;
pub mod erosion;
pub mod filter;
pub mod granular;
mod interpolation;
pub mod lab440;
pub mod lab_drive;
pub mod limiter;
pub mod loudness;
pub mod modulation;
pub mod multiband_filter;
pub mod ott;
pub mod reverb;
pub mod saturator;
pub mod shaper;
pub mod transient_shaper;
pub mod utility_pro;

pub type StereoFrame = [f32; 2];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalProperty {
    Amplitude,
    Frequency,
    Timbre,
    Phase,
    Time,
    Spatial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParameterId(pub u32);

#[derive(Debug, Clone, Copy)]
pub struct ParameterSpec {
    pub id: ParameterId,
    pub key: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

impl ParameterSpec {
    pub fn validate(&self, value: f32) -> Result<(), PrimitiveError> {
        if !value.is_finite() || !(self.min..=self.max).contains(&value) {
            return Err(PrimitiveError::InvalidValue {
                parameter: self.id,
                value,
                min: self.min,
                max: self.max,
            });
        }
        Ok(())
    }
}

#[derive(Debug)]
pub struct PrimitiveInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub properties: &'static [SignalProperty],
    pub parameters: &'static [ParameterSpec],
}

#[derive(Debug, Clone, Copy)]
pub struct ProcessSpec {
    sample_rate: f64,
}

impl ProcessSpec {
    pub fn new(sample_rate: f64) -> Result<Self, PrimitiveError> {
        if !sample_rate.is_finite() || sample_rate <= 0.0 {
            return Err(PrimitiveError::InvalidSampleRate(sample_rate));
        }
        Ok(Self { sample_rate })
    }

    pub fn sample_rate(self) -> f64 {
        self.sample_rate
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrimitiveError {
    InvalidSampleRate(f64),
    UnknownParameter(ParameterId),
    InvalidValue {
        parameter: ParameterId,
        value: f32,
        min: f32,
        max: f32,
    },
}

impl fmt::Display for PrimitiveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSampleRate(rate) => {
                write!(formatter, "Invalid sample rate: {rate}")
            }
            Self::UnknownParameter(parameter) => {
                write!(formatter, "Unknown parameter: {}", parameter.0)
            }
            Self::InvalidValue {
                parameter,
                value,
                min,
                max,
            } => write!(
                formatter,
                "Invalid value {value} for parameter {}; expected a finite number between {min} and {max}",
                parameter.0
            ),
        }
    }
}

impl std::error::Error for PrimitiveError {}

/// Exact fixed-point check for small, self-contained sample recurrences only.
/// A single zero must produce +0 and leave *all* state (including meters,
/// smoothers and filters) unchanged. These processors use constant controls
/// within a block and their block meters don't feed the audio calculation.
/// Copy makes this a bounded stack probe, never a clone of a heap buffer.
/// Not for time-dependent processors or ones with block-dependent behaviour.
fn silent_fixed_point<P: Primitive + Copy + PartialEq>(processor: &P) -> bool {
    let mut probe = *processor;
    let mut zero = [[0.0; 2]];
    probe.process(&mut zero);
    zero[0].map(f32::to_bits) == [0; 2] && probe == *processor
}

pub trait Primitive: Send {
    fn info(&self) -> &'static PrimitiveInfo;
    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError>;
    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), PrimitiveError>;
    /// Opt-in algorithm revision. The original sound remains the default for old projects.
    fn set_v2(&mut self, _active: bool) {}
    /// V3 processors build on V2. Called after set_v2 on revision changes.
    fn set_v3(&mut self, _active: bool) {}
    /// V4 is applied after the earlier revisions, including on a downgrade.
    fn set_v4(&mut self, _active: bool) {}
    /// V5 selects the revised room pickup or early automatic makeup.
    fn set_v5(&mut self, _active: bool) {}
    /// V6 recognizes separated repeats during automatic makeup.
    fn set_v6(&mut self, _active: bool) {}
    fn band_change_db(&self) -> Option<[f32; 3]> {
        None
    }
    fn prepare(&mut self, specification: ProcessSpec);
    fn process(&mut self, frames: &mut [StereoFrame]);
    /// Processes the block with an auxiliary sidechain signal if the node receives one.
    fn process_sidechain(
        &mut self,
        frames: &mut [StereoFrame],
        _sidechain: Option<&[StereoFrame]>,
    ) {
        self.process(frames);
    }
    /// Try to advance a block of exact zeroes on both main and auxiliary inputs.
    /// Return true only when leaving audio untouched is equivalent to processing
    /// every frame, including control outputs, meters, tails and future state.
    /// Return false without side effects for normal processing. Opt in only for
    /// nodes whose zero-input behaviour is known, never from a level threshold.
    fn process_silence(&mut self, _frames: usize) -> bool {
        false
    }
    /// Mono control voltage emitted by the most recent processing block, if available.
    fn control_output(&self) -> Option<&[f32]> {
        None
    }
    /// Latest detector level (0..1) or modulated filter frequency (Hz), for the rack display.
    fn monitor_value(&self) -> Option<f32> {
        None
    }
    /// Current gain reduction in positive dB (for Compressor/Limiter GR meters).
    fn gain_reduction_db(&self) -> f32 {
        0.0
    }
    /// Updates the transport tempo (BPM) for tempo-synced effects.
    fn set_tempo_bpm(&mut self, _bpm: f64) {}
    /// Provides the musical position (`beat`) at the start of the current block for exact phase sync.
    fn set_transport_beat(&mut self, _beat: Option<f64>) {}
    fn reset(&mut self);
    fn is_bypassed(&self) -> bool;
    fn set_bypassed(&mut self, bypassed: bool);
}
