use std::fmt;

pub mod amplitude;
pub mod compressor;
pub mod disperser;
pub mod echo;
pub mod erosion;
pub mod filter;
pub mod granular;
pub mod limiter;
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

pub trait Primitive: Send {
    fn info(&self) -> &'static PrimitiveInfo;
    fn parameter(&self, parameter: ParameterId) -> Result<f32, PrimitiveError>;
    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), PrimitiveError>;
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
