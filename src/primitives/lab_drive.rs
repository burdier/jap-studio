//! Host adapter for Lab Drive. Parameters 8..22 are the three circuit cards,
//! not the input lanes. Swapping jumpers therefore preserves their automation.
use super::*;
pub use lab440_engine::primitives::lab440::drive::{Engine, LATENCY, ORDERS, curve, warm_curve};

pub const ID: &str = "hay.fx.lab_drive";

macro_rules! control {
    ($id:literal, $key:literal, $name:literal, $unit:literal, $lo:expr, $hi:expr, $default:expr) => {
        ParameterSpec {
            id: ParameterId($id),
            key: $key,
            name: $name,
            unit: $unit,
            min: $lo,
            max: $hi,
            default: $default,
        }
    };
}

const PARAMS: [ParameterSpec; 31] = [
    control!(0, "low", "Low split", "Hz", 40., 700., 180.),
    control!(1, "high", "High split", "Hz", 900., 12000., 3200.),
    control!(2, "mix", "Dry/Wet", "%", 0., 100., 80.),
    control!(3, "output", "Output", "dB", -24., 12., 0.),
    control!(4, "feedback", "Feedback", "%", 0., 70., 0.),
    control!(5, "solo", "Listen", "lane", 0., 3., 0.),
    control!(6, "route", "Routing", "mode", 0., 2., 0.),
    control!(7, "order", "Patch order", "path", 0., 5., 0.),
    control!(8, "a_type", "A circuit", "type", 0., 4., 1.),
    control!(9, "a_drive", "A drive", "%", 0., 100., 24.),
    control!(10, "a_bias", "A bias", "%", -100., 100., 0.),
    control!(11, "a_gain", "A level", "dB", -18., 12., 0.),
    control!(12, "a_cv", "A CV depth", "%", -100., 100., 0.),
    control!(13, "b_type", "B circuit", "type", 0., 4., 2.),
    control!(14, "b_drive", "B drive", "%", 0., 100., 42.),
    control!(15, "b_bias", "B bias", "%", -100., 100., 8.),
    control!(16, "b_gain", "B level", "dB", -18., 12., 0.),
    control!(17, "b_cv", "B CV depth", "%", -100., 100., 25.),
    control!(18, "c_type", "C circuit", "type", 0., 4., 3.),
    control!(19, "c_drive", "C drive", "%", 0., 100., 31.),
    control!(20, "c_bias", "C bias", "%", -100., 100., 0.),
    control!(21, "c_gain", "C level", "dB", -18., 12., 0.),
    control!(22, "c_cv", "C CV depth", "%", -100., 100., 0.),
    control!(23, "input", "Input", "dB", -18., 18., 0.),
    control!(24, "hq", "Quality", "mode", 0., 1., 0.),
    control!(25, "a_off", "A bypass", "mode", 0., 1., 0.),
    control!(26, "b_off", "B bypass", "mode", 0., 1., 0.),
    control!(27, "c_off", "C bypass", "mode", 0., 1., 0.),
    control!(28, "punch", "Punch", "%", 0., 100., 0.),
    control!(29, "warm", "Voicing", "mode", 0., 1., 0.),
    control!(30, "body", "Body", "%", 0., 100., 65.),
];

#[derive(Clone, Copy, PartialEq)]
pub struct LabDrive {
    core: Engine,
    rate: f64,
    params: [f32; 31],
    changed: bool,
    bypassed: bool,
}

impl LabDrive {
    pub const INFO: &'static PrimitiveInfo = &PrimitiveInfo {
        id: "elevate.lab440.multidrive",
        name: "Lab Drive",
        properties: &[SignalProperty::Timbre, SignalProperty::Amplitude],
        parameters: &PARAMS,
    };
    pub fn new(spec: ProcessSpec) -> Self {
        Self {
            rate: spec.sample_rate(),
            core: Engine::new(spec.sample_rate()),
            params: PARAMS.map(|p| p.default),
            changed: true,
            bypassed: false,
        }
    }
}

impl Primitive for LabDrive {
    fn info(&self) -> &'static PrimitiveInfo {
        Self::INFO
    }
    fn parameter(&self, id: ParameterId) -> Result<f32, PrimitiveError> {
        self.params
            .get(id.0 as usize)
            .copied()
            .ok_or(PrimitiveError::UnknownParameter(id))
    }
    fn set_parameter(&mut self, id: ParameterId, v: f32) -> Result<(), PrimitiveError> {
        let spec = PARAMS
            .get(id.0 as usize)
            .ok_or(PrimitiveError::UnknownParameter(id))?;
        spec.validate(v)?;
        if matches!(id.0, 5..=8 | 13 | 18 | 24..=27 | 29) && v.fract() != 0. {
            return Err(PrimitiveError::InvalidValue {
                parameter: id,
                value: v,
                min: spec.min,
                max: spec.max,
            });
        }
        self.changed |= self.params[id.0 as usize] != v;
        self.params[id.0 as usize] = v;
        Ok(())
    }
    fn prepare(&mut self, spec: ProcessSpec) {
        self.rate = spec.sample_rate();
        self.reset();
    }
    fn reset(&mut self) {
        self.core = Engine::new(self.rate);
        self.changed = true;
    }
    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.process_sidechain(frames, None);
    }
    fn process_sidechain(&mut self, frames: &mut [StereoFrame], key: Option<&[StereoFrame]>) {
        if self.bypassed {
            return;
        }
        if self.changed {
            self.core.configure_voicing(&self.params);
            self.changed = false;
        }
        self.core.process(frames, key);
    }
    fn monitor_value(&self) -> Option<f32> {
        Some(self.core.cv())
    }
    fn process_silence(&mut self, _frames: usize) -> bool {
        self.bypassed || (!self.changed && self.core.resting())
    }
    fn is_bypassed(&self) -> bool {
        self.bypassed
    }
    fn set_bypassed(&mut self, bypassed: bool) {
        self.bypassed = bypassed;
    }
}
