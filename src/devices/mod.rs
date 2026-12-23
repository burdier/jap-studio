//! Built-in devices: public descriptor/factory, DSP prepared outside the audio callback.
pub mod audio_component;
pub mod filter;
pub mod fx_gain;
pub mod sampler;
#[cfg(feature = "ui")]
pub mod serum_import;
pub mod spectrum;
pub use lab440_engine::devices::lab440;
pub mod synth;
pub mod utility;
pub mod utility_slot;
#[cfg(feature = "ui")]
pub mod vital_import;

use crate::{ComponentError, ParameterId, ParameterSpec, ProcessSpec, StereoFrame};

pub trait Device: Send {
    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), ComponentError>;
    fn set_bypassed(&mut self, bypassed: bool) -> Result<(), ComponentError>;
    fn process(&mut self, frames: &mut [StereoFrame]);
    fn reset(&mut self);
}

pub struct DeviceDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub parameters: &'static [ParameterSpec],
    /// Only construct/prepare from the control thread.
    pub create: fn(ProcessSpec) -> Result<Box<dyn Device>, ComponentError>,
}

pub fn find(id: &str) -> Option<&'static DeviceDescriptor> {
    match id {
        "hay.utility" => Some(&utility::DESCRIPTOR),
        spectrum::ID => Some(&spectrum::DESCRIPTOR),
        _ => None,
    }
}
