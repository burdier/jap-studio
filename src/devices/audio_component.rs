//! Native instance of a validated Lua graph; buffers and nodes are prepared off the RT thread.
use super::Device;
use crate::{
    ComponentError, ParameterId, ProcessSpec, StereoFrame,
    primitives::{
        Primitive, amplitude::Volume, compressor::Compressor, disperser::Disperser, echo::Echo,
        erosion::Erosion, filter::Filter, granular::Granular, limiter::Limiter,
        modulation::ModulationFx, multiband_filter::MultibandFilter, ott::Ott, reverb::Reverb,
        saturator::Saturator, shaper::Shaper, transient_shaper::TransientShaper,
        utility_pro::UtilityPro,
    },
    scripting::audio_components::{AudioComponent, NativeKind},
};
use std::sync::Arc;

const BLOCK: usize = 512;

fn silent(frames: &[StereoFrame]) -> bool {
    // Comparisons with floating-point zero can miss subnormals under DAZ.
    frames.as_flattened().iter().all(|s| s.to_bits() == 0)
}

pub struct AudioComponentDevice {
    descriptor: Arc<AudioComponent>,
    processors: Vec<Box<dyn Primitive>>,
    incoming: Vec<Vec<usize>>,
    buffers: Vec<Box<[StereoFrame; BLOCK]>>,
    scratch: Box<[StereoFrame; BLOCK]>,
    revision: u8,
    volume_macro: Option<f32>,
    bypassed: bool,
}

impl AudioComponentDevice {
    pub fn new(descriptor: Arc<AudioComponent>, spec: ProcessSpec) -> Result<Self, ComponentError> {
        let count = descriptor.nodes.len();
        let mut processors = Vec::with_capacity(count);
        for node in &descriptor.nodes {
            let mut primitive: Box<dyn Primitive> = match node.kind {
                NativeKind::Lab440(m) => {
                    Box::new(crate::primitives::lab440::RackModule::new(m, spec))
                }
                NativeKind::LabDrive => Box::new(crate::primitives::lab_drive::LabDrive::new(spec)),
                NativeKind::Volume => Box::new(Volume::new(spec)),
                NativeKind::Filter => Box::new(Filter::new(spec)),
                NativeKind::Compressor => {
                    let mut comp = Compressor::new(spec);
                    comp.configure_detector(descriptor.detector.0, descriptor.detector.1);
                    Box::new(comp)
                }
                NativeKind::Limiter => Box::new(Limiter::new(spec)),
                NativeKind::Echo => Box::new(Echo::new(spec)),
                NativeKind::Reverb => Box::new(Reverb::new(spec)),
                NativeKind::TransientShaper => Box::new(TransientShaper::new(spec)),
                NativeKind::Saturator => Box::new(Saturator::new(spec)),
                NativeKind::Shaper => Box::new(Shaper::new(spec)),
                NativeKind::Disperser => Box::new(Disperser::new(spec)),
                NativeKind::Modulation => Box::new(ModulationFx::new(spec)),
                NativeKind::MultibandFilter => Box::new(MultibandFilter::new(spec)),
                NativeKind::Granular => Box::new(Granular::new(spec)),
                NativeKind::Erosion => Box::new(Erosion::new(spec)),
                NativeKind::Ott => Box::new(Ott::new(spec)),
                NativeKind::UtilityPro => Box::new(UtilityPro::new(spec)),
            };
            for (id, value) in node.values.iter().enumerate() {
                primitive.set_parameter(ParameterId(id as u32), *value)?;
            }
            primitive.reset();
            processors.push(primitive);
        }
        let mut incoming = vec![Vec::new(); count + 2];
        for &(from, to) in &descriptor.edges {
            incoming[to].push(from);
        }
        let buffers = (0..=count).map(|_| Box::new([[0.0; 2]; BLOCK])).collect();
        let volume_macro = (descriptor.id == "hay.fx.double_volume"
            && descriptor.nodes.len() == 2
            && descriptor
                .nodes
                .iter()
                .all(|n| n.kind == NativeKind::Volume)
            && descriptor
                .controls
                .iter()
                .any(|c| c.id == 0 && c.targets.len() == 2 && c.min >= 0.))
        .then_some(1.);
        Ok(Self {
            descriptor,
            processors,
            incoming,
            buffers,
            scratch: Box::new([[0.0; 2]; BLOCK]),
            revision: 0,
            volume_macro,
            bypassed: false,
        })
    }

    pub fn descriptor(&self) -> &AudioComponent {
        &self.descriptor
    }

    fn process_chunk(
        &mut self,
        frames: &mut [StereoFrame],
        sidechain: Option<&[StereoFrame]>,
        allow_sleep: bool,
    ) {
        let can_sleep = allow_sleep && sidechain.is_none_or(silent);
        let count = self.processors.len();
        self.buffers[count][..frames.len()].copy_from_slice(frames);
        for &node in &self.descriptor.order {
            if node >= count {
                continue;
            }
            let scratch = &mut self.scratch[..frames.len()];
            scratch.fill([0.0; 2]);
            for &source in &self.incoming[node] {
                for (out, input) in scratch.iter_mut().zip(self.buffers[source].iter()) {
                    out[0] += input[0];
                    out[1] += input[1];
                }
            }
            // Check the actual sum at every node. An upstream tail or generator
            // can wake a downstream effect in the very same block.
            let processor = &mut self.processors[node];
            if !(can_sleep && silent(scratch) && processor.process_silence(scratch.len())) {
                processor.process_sidechain(scratch, sidechain);
            }
            self.buffers[node][..frames.len()].copy_from_slice(scratch);
        }
        frames.fill([0.0; 2]);
        for &source in &self.incoming[count + 1] {
            for (out, input) in frames.iter_mut().zip(self.buffers[source].iter()) {
                out[0] += input[0];
                out[1] += input[1];
            }
        }
    }

    pub fn process_sidechain(
        &mut self,
        frames: &mut [StereoFrame],
        sidechain: Option<&[StereoFrame]>,
    ) {
        self.process_sidechain_with_sleep(frames, sidechain, true);
    }

    pub fn process_sidechain_with_sleep(
        &mut self,
        frames: &mut [StereoFrame],
        sidechain: Option<&[StereoFrame]>,
        allow_sleep: bool,
    ) {
        if self.bypassed {
            return;
        }
        let mut offset = 0;
        while offset < frames.len() {
            let len = (frames.len() - offset).min(BLOCK);
            static SILENCE: [StereoFrame; BLOCK] = [[0.; 2]; BLOCK];
            let sc_slice =
                sidechain.map(|sc| sc.get(offset..offset + len).unwrap_or(&SILENCE[..len]));
            self.process_chunk(&mut frames[offset..offset + len], sc_slice, allow_sleep);
            offset += len;
        }
    }

    pub fn monitor_value(&self) -> Option<f32> {
        self.processors.first()?.monitor_value()
    }

    pub fn control_output(&self) -> Option<&[f32]> {
        self.processors.first()?.control_output()
    }

    pub fn band_change_db(&self) -> Option<[f32; 3]> {
        self.processors.first()?.band_change_db()
    }

    pub fn gain_reduction_db(&self) -> f32 {
        self.processors
            .iter()
            .map(|p| p.gain_reduction_db())
            .fold(0.0_f32, |acc, v| if v.abs() > acc.abs() { v } else { acc })
    }

    pub fn set_tempo_bpm(&mut self, bpm: f64) {
        if bpm.is_finite() && bpm >= 20.0 {
            for p in &mut self.processors {
                p.set_tempo_bpm(bpm);
            }
        }
    }

    pub fn set_transport_beat(&mut self, beat: Option<f64>) {
        for p in &mut self.processors {
            p.set_transport_beat(beat);
        }
    }
}

impl Device for AudioComponentDevice {
    fn set_parameter(&mut self, parameter: ParameterId, value: f32) -> Result<(), ComponentError> {
        let control = self
            .descriptor
            .controls
            .iter()
            .find(|control| control.id == parameter.0)
            .ok_or(crate::PrimitiveError::UnknownParameter(parameter))?;
        if !control.accepts(value) {
            return Err(crate::PrimitiveError::InvalidValue {
                parameter,
                value,
                min: control.min,
                max: control.max,
            }
            .into());
        }
        if control.sound_switch() {
            if self.revision == value as u8 {
                return Ok(());
            }
            self.revision = value as u8;
            for p in &mut self.processors {
                p.set_v2(self.revision >= 1);
                p.set_v3(self.revision >= 2);
                p.set_v4(self.revision >= 3);
                p.set_v5(self.revision >= 4);
                p.set_v6(self.revision >= 5);
            }
            if let Some(level) = self.volume_macro {
                for p in &mut self.processors {
                    p.set_parameter(
                        Volume::GAIN,
                        if self.revision >= 1 {
                            level.sqrt()
                        } else {
                            level
                        },
                    )?;
                }
            }
            return Ok(());
        }
        // In V2 the displayed factor describes the pair, not each stage.
        let value = if parameter.0 == 0
            && let Some(level) = self.volume_macro.as_mut()
        {
            *level = value;
            if self.revision >= 1 {
                value.sqrt()
            } else {
                value
            }
        } else {
            value
        };
        for &(node, parameter) in &control.targets {
            self.processors[node].set_parameter(parameter, value)?;
        }
        Ok(())
    }

    fn set_bypassed(&mut self, bypassed: bool) -> Result<(), ComponentError> {
        self.bypassed = bypassed;
        Ok(())
    }

    fn process(&mut self, frames: &mut [StereoFrame]) {
        self.process_sidechain(frames, None);
    }

    fn reset(&mut self) {
        for node in &mut self.processors {
            node.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::audio_components::parse;

    fn matched_pair(source: &str) -> [AudioComponentDevice; 2] {
        let descriptor = Arc::new(parse(source).unwrap());
        let spec = ProcessSpec::new(48_000.0).unwrap();
        std::array::from_fn(|_| AudioComponentDevice::new(descriptor.clone(), spec).unwrap())
    }

    fn compare_block(
        [reference, suspended]: &mut [AudioComponentDevice; 2],
        frames: &[StereoFrame],
        sidechain: Option<&[StereoFrame]>,
    ) {
        let mut expected = frames.to_vec();
        let mut actual = expected.clone();
        reference.process_sidechain_with_sleep(&mut expected, sidechain, false);
        suspended.process_sidechain(&mut actual, sidechain);
        let id = &reference.descriptor().id;
        for (i, (a, b)) in actual.iter().zip(&expected).enumerate() {
            assert_eq!(a.map(f32::to_bits), b.map(f32::to_bits), "{id} frame {i}");
        }
        assert_eq!(
            reference.control_output(),
            suspended.control_output(),
            "{id}"
        );
        assert_eq!(reference.monitor_value(), suspended.monitor_value(), "{id}");
        assert_eq!(
            reference.gain_reduction_db().to_bits(),
            suspended.gain_reduction_db().to_bits(),
            "{id}"
        );
    }

    #[test]
    fn sleeping_nodes_match_active_graph_through_tails_and_parameter_changes() {
        macro_rules! asset {
            ($name:literal) => {
                include_str!(concat!(
                    "../../assets/scripts/components/audio/",
                    $name,
                    ".lua"
                ))
            };
        }
        for source in [
            asset!("double_volume"),
            asset!("disperser"),
            asset!("ott"),
            asset!("multiband_filter"),
            asset!("saturator"),
            asset!("transient_shaper"),
            asset!("utility_pro"),
            asset!("lab440_follower"),
            asset!("lab440_rc_env"),
        ] {
            let mut pair = matched_pair(source);
            let zero = [[0.; 2]; 513];
            compare_block(&mut pair, &zero, None);
            // The default controls settle at a fixed point before the first hit.
            assert!(
                pair[1].processors[0].process_silence(128),
                "{}",
                pair[1].descriptor().id
            );
            let mut hit = zero;
            hit[0] = [0.75, -0.8];
            hit[512] = [0., 1e-20];
            compare_block(&mut pair, &hit, None);
            for block in 0..240 {
                if block == 5 || block == 215 {
                    for device in &mut pair {
                        let control = &device.descriptor().controls[0];
                        let value = if block == 5 {
                            control.max
                        } else {
                            control.default
                        };
                        device
                            .set_parameter(ParameterId(control.id), value)
                            .unwrap();
                    }
                }
                compare_block(&mut pair, &zero[..[511, 64, 513, 128][block % 4]], None);
            }
            compare_block(&mut pair, &hit, None);
        }
    }

    #[test]
    fn sidechain_wakes_a_silent_control_node_and_its_release_never_replays_old_cv() {
        let mut pair = matched_pair(include_str!(
            "../../assets/scripts/components/audio/lab440_slew.lua"
        ));
        for device in &mut pair {
            device.set_parameter(ParameterId(1), 2.).unwrap();
        }
        let zero = [[0.; 2]; 512];
        compare_block(&mut pair, &zero, Some(&zero));
        let mut gate = zero;
        gate[504] = [1., 0.];
        compare_block(&mut pair, &zero, Some(&gate));
        assert!(pair[1].control_output().unwrap()[504] > 0.);
        for _ in 0..9 {
            compare_block(&mut pair, &zero, Some(&zero));
        }
        assert_eq!(pair[1].control_output().unwrap(), &[0.; 512]);
    }

    #[test]
    fn two_independent_instances_process_and_bypass_real_audio() {
        let source = include_str!("../../assets/scripts/components/audio/double_volume.lua");
        let descriptor = Arc::new(parse(source).unwrap());
        let spec = ProcessSpec::new(48_000.0).unwrap();
        let mut first = AudioComponentDevice::new(descriptor.clone(), spec).unwrap();
        let mut second = AudioComponentDevice::new(descriptor, spec).unwrap();
        first.set_parameter(ParameterId(0), 0.5).unwrap();
        let mut signal = vec![[0.8, -0.4]; 4096];
        first.process(&mut signal);
        assert!((signal.last().unwrap()[0] - 0.2).abs() < 0.005);
        assert!((signal.last().unwrap()[1] + 0.1).abs() < 0.005);
        let mut unchanged = vec![[0.8, -0.4]; 4096];
        second.process(&mut unchanged);
        assert!((unchanged.last().unwrap()[0] - 0.8).abs() < 0.005);
        first.set_bypassed(true).unwrap();
        let mut dry = vec![[0.8, -0.4]; 64];
        first.process(&mut dry);
        assert_eq!(dry[0], [0.8, -0.4]);
    }

    #[test]
    fn parallel_paths_sum_without_normalizing() {
        let source = include_str!("../../assets/scripts/components/audio/double_volume.lua")
            .replace(
                "{ from = \"first\", to = \"second\" },",
                "{ from = \"input\", to = \"second\" },",
            )
            .replace(
                "{ from = \"second\", to = \"output\" },",
                "{ from = \"first\", to = \"output\" },\n{ from = \"second\", to = \"output\" },",
            );
        let descriptor = Arc::new(parse(&source).unwrap());
        let mut device =
            AudioComponentDevice::new(descriptor, ProcessSpec::new(48_000.0).unwrap()).unwrap();
        let mut frames = vec![[0.25, -0.25]; 1024];
        device.process(&mut frames);
        assert!((frames.last().unwrap()[0] - 0.5).abs() < 0.005);
        assert!((frames.last().unwrap()[1] + 0.5).abs() < 0.005);
    }
}
