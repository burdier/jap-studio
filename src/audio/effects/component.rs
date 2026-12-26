//! Lua component instance prepared outside RT and shared with an FX plan.
use elevate::{
    ParameterId, ProcessSpec,
    devices::{Device, audio_component::AudioComponentDevice},
    scripting::audio_components::AudioComponent,
};
use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

struct PreparedComponent {
    processor: UnsafeCell<AudioComponentDevice>,
}
// ComponentEffect's CAS serializes writers; preparation publishes via RCU.
unsafe impl Send for PreparedComponent {}
unsafe impl Sync for PreparedComponent {}

pub(crate) struct ComponentEffect {
    descriptor: Arc<AudioComponent>,
    pub patch: Option<String>,
    processor: crate::audio::publication::Publication<
        std::collections::BTreeMap<u32, Arc<PreparedComponent>>,
    >,
    preparation: std::sync::Mutex<()>,
    active_rate: AtomicU32,
    band_db: [AtomicU32; 3],
    last_gr_db: AtomicU32,
    monitor: AtomicU32,
    bpm: AtomicU32,
    controls: Vec<(ParameterId, AtomicU32)>,
    busy: AtomicBool,
}

// process is the sole writer to the processor; the UI only publishes atomic values.
unsafe impl Send for ComponentEffect {}
unsafe impl Sync for ComponentEffect {}

impl ComponentEffect {
    pub fn band_change_db(&self) -> [f32; 3] {
        self.band_db
            .each_ref()
            .map(|db| f32::from_bits(db.load(Ordering::Relaxed)))
    }
    pub fn sample_rate(&self) -> u32 {
        self.active_rate.load(Ordering::Relaxed)
    }
    /// Algorithmic lookahead latency in frames at the component's current active sample rate.
    pub fn latency_samples(&self) -> u64 {
        let sr = self.sample_rate().max(8_000) as f32;
        let count = self.descriptor.nodes.len();
        let param_value = |node_idx: usize, pid: ParameterId| -> f32 {
            if let Some(control) = self
                .descriptor
                .controls
                .iter()
                .find(|c| c.targets.contains(&(node_idx, pid)))
                && let Some((_, atom)) = self.controls.iter().find(|(id, _)| id.0 == control.id)
            {
                return f32::from_bits(atom.load(Ordering::Relaxed));
            }
            self.descriptor.nodes[node_idx]
                .values
                .get(pid.0 as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let mut incoming = vec![Vec::new(); count + 2];
        for &(from, to) in &self.descriptor.edges {
            if to < incoming.len() {
                incoming[to].push(from);
            }
        }
        let mut latencies = vec![0u64; count + 2];
        for &node_idx in &self.descriptor.order {
            if node_idx >= count {
                continue;
            }
            let in_lat = incoming[node_idx]
                .iter()
                .map(|&src| latencies.get(src).copied().unwrap_or(0))
                .max()
                .unwrap_or(0);
            let self_lat = match self.descriptor.nodes[node_idx].kind {
                elevate::scripting::audio_components::NativeKind::LabDrive => {
                    if param_value(node_idx, ParameterId(24)) >= 0.5 {
                        elevate::primitives::lab_drive::LATENCY as u64
                    } else {
                        0
                    }
                }
                elevate::scripting::audio_components::NativeKind::Limiter => {
                    let mode = param_value(node_idx, elevate::primitives::limiter::LOOKAHEAD)
                        .round()
                        .clamp(0.0, 2.0) as u8;
                    let ms = match mode {
                        0 => 1.5,
                        2 => 6.0,
                        _ => 3.0,
                    };
                    ((sr * ms * 0.001).round() as usize).clamp(1, 2047) as u64
                }
                elevate::scripting::audio_components::NativeKind::Compressor => {
                    let ms = param_value(node_idx, elevate::primitives::compressor::LOOKAHEAD);
                    if ms <= 0.05 {
                        0
                    } else {
                        ((sr * ms * 0.001).round() as usize).clamp(1, 4095) as u64
                    }
                }
                _ => 0,
            };
            latencies[node_idx] = in_lat.saturating_add(self_lat);
        }
        incoming
            .get(count + 1)
            .into_iter()
            .flatten()
            .map(|&src| latencies.get(src).copied().unwrap_or(0))
            .max()
            .unwrap_or(0)
    }
    pub fn monitor_value(&self) -> f32 {
        f32::from_bits(self.monitor.load(Ordering::Relaxed))
    }
    pub fn gain_reduction_db(&self) -> f32 {
        f32::from_bits(self.last_gr_db.load(Ordering::Relaxed))
    }
    pub fn set_bpm(&self, bpm: f32) {
        if bpm.is_finite() && bpm >= 20.0 {
            self.bpm.store(bpm.to_bits(), Ordering::Relaxed);
        }
    }
    pub fn descriptor(&self) -> &Arc<AudioComponent> {
        &self.descriptor
    }
    pub fn prepare(descriptor: Arc<AudioComponent>, rate: u32) -> Result<Arc<Self>, String> {
        Self::prepare_patch(descriptor, rate, None)
    }
    pub fn prepare_patch(
        base: Arc<AudioComponent>,
        rate: u32,
        patch: Option<&str>,
    ) -> Result<Arc<Self>, String> {
        use elevate::scripting::audio_components::patch::Patch;
        let descriptor = match patch {
            Some(data) => Arc::new(Patch::decode(Some(data))?.compile(&base)?),
            None => base,
        };
        let spec = ProcessSpec::new(rate as f64).map_err(|e| e.to_string())?;
        let processor =
            AudioComponentDevice::new(descriptor.clone(), spec).map_err(|e| e.to_string())?;
        let controls = descriptor
            .controls
            .iter()
            .map(|c| (ParameterId(c.id), AtomicU32::new(c.default.to_bits())))
            .collect();
        Ok(Arc::new(Self {
            patch: patch.map(str::to_owned),
            descriptor,
            processor: crate::audio::publication::Publication::new(
                std::collections::BTreeMap::from([(
                    rate,
                    Arc::new(PreparedComponent {
                        processor: UnsafeCell::new(processor),
                    }),
                )]),
            ),
            active_rate: AtomicU32::new(rate),
            monitor: AtomicU32::new(0),
            band_db: Default::default(),
            last_gr_db: AtomicU32::new(0.0_f32.to_bits()),
            bpm: AtomicU32::new(120.0_f32.to_bits()),
            preparation: std::sync::Mutex::new(()),
            controls,
            busy: AtomicBool::new(false),
        }))
    }

    pub fn prepare_rate(&self, rate: u32) {
        if self.processor.read(|p| p.contains_key(&rate)) {
            return;
        }
        let _guard = self.preparation.lock().unwrap();
        if self.processor.read(|p| p.contains_key(&rate)) {
            return;
        }
        // rate comes from a valid CPAL configuration; the descriptor was already validated.
        let spec = ProcessSpec::new(rate as f64).expect("Valid output sample rate");
        let mut processor = AudioComponentDevice::new(self.descriptor.clone(), spec)
            .expect("Previously prepared descriptor");
        for (id, value) in &self.controls {
            processor
                .set_parameter(*id, f32::from_bits(value.load(Ordering::Acquire)))
                .expect("Validated control");
        }
        use elevate::devices::Device;
        processor.reset();
        let mut prepared = self.processor.read(|p| p.clone());
        prepared.insert(
            rate,
            Arc::new(PreparedComponent {
                processor: UnsafeCell::new(processor),
            }),
        );
        self.processor.publish(prepared);
    }
    pub fn set(&self, parameter: u32, value: f32) -> Result<(), String> {
        let control = self
            .controls
            .iter()
            .find(|(id, _)| id.0 == parameter)
            .ok_or("Control does not exist")?;
        let spec = self
            .descriptor
            .controls
            .iter()
            .find(|c| c.id == parameter)
            .ok_or("Control does not exist")?;
        if !spec.accepts(value) {
            return Err("Control value out of range".into());
        }
        control.1.store(value.to_bits(), Ordering::Release);
        Ok(())
    }

    pub fn process_automated_sidechain(
        &self,
        frames: &mut [[f32; 2]],
        rate: u32,
        automated: Option<(
            &elevate::musical::track_automation::TrackAutomation,
            elevate::musical::fx::FxId,
            f64,
            &elevate::musical::env_follower::EnvLevelMap,
        )>,
        sidechain: Option<&[[f32; 2]]>,
        bpm: Option<f64>,
        transport_beat: Option<f64>,
        control_out: Option<&mut [f32]>,
    ) {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            frames.fill([0.0; 2]);
            return;
        }
        let effective_bpm = if let Some(b) = bpm.filter(|b| b.is_finite() && *b >= 20.0) {
            self.bpm.store((b as f32).to_bits(), Ordering::Relaxed);
            b
        } else {
            f64::from(f32::from_bits(self.bpm.load(Ordering::Relaxed)))
        };
        self.processor.read(|variants| {
            let Some(prepared) = variants.get(&rate) else {
                frames.fill([0.; 2]);
                return;
            };
            self.active_rate.store(rate, Ordering::Relaxed);
            let processor = unsafe { &mut *prepared.processor.get() };
            processor.set_tempo_bpm(effective_bpm);
            processor.set_transport_beat(
                transport_beat.or_else(|| automated.map(|(_, _, beat, _)| beat)),
            );
            for (id, value) in &self.controls {
                let base_raw = f32::from_bits(value.load(Ordering::Acquire));
                // Oversampling changes the rack latency. Only a host edit can
                // publish a matching compensation plan, never a block LFO.
                let fixed = (id.0 == 24
                    && self.descriptor.id == elevate::primitives::lab_drive::ID)
                    || (id.0 == elevate::scripting::audio_components::SOUND
                        && self.descriptor.controls.iter().any(|c| c.sound_switch()));
                let effective = if !fixed
                    && let Some((auto, fx_id, beat, envs)) = automated
                    && let Some(spec) = self.descriptor.controls.iter().find(|c| c.id == id.0)
                    && let Some(norm) = auto.evaluate_fx_param_modulated_with_envs(
                        fx_id,
                        id.0,
                        beat,
                        effective_bpm,
                        spec.fraction(base_raw),
                        envs,
                    ) {
                    spec.from_fraction(norm)
                } else {
                    base_raw
                };
                let _ = processor.set_parameter(*id, effective);
            }
            processor.process_sidechain_with_sleep(frames, sidechain, super::sleep_enabled());
            // Patched plans cap each block at 512 frames. Copy before releasing the
            // processor so a concurrent render can never replace this block's CV.
            if let Some(dst) = control_out
                && let Some(src) = processor.control_output()
            {
                let n = dst.len().min(src.len()).min(frames.len());
                dst[..n].copy_from_slice(&src[..n]);
            }
            if let Some(v) = processor.monitor_value() {
                self.monitor.store(v.to_bits(), Ordering::Relaxed);
            }
            if let Some(bands) = processor.band_change_db() {
                for (meter, db) in self.band_db.iter().zip(bands) {
                    meter.store(db.to_bits(), Ordering::Relaxed);
                }
            }
            self.last_gr_db
                .store(processor.gain_reduction_db().to_bits(), Ordering::Relaxed);
        });
        self.busy.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::effects::{Plan, Rack, Routing};
    use elevate::{Primitive, primitives::filter::Filter};
    #[test]
    fn routing_prepares_real_rate_preserves_controls_and_does_not_reset_on_republish() {
        let descriptor = Arc::new(
            elevate::scripting::audio_components::parse(include_str!(
                "../../../assets/scripts/components/audio/filter.lua"
            ))
            .unwrap(),
        );
        let effect = ComponentEffect::prepare(descriptor, 48000).unwrap();
        effect.set(0, 300.).unwrap();
        let id = elevate::musical::fx::FxId(1);
        let rack = Rack::new(Plan::Component(id, effect.clone(), None), 0);
        let routing = Routing::new();
        routing.set(Some(rack.clone()), 96000);

        let mut native = Filter::new(ProcessSpec::new(96000.).unwrap());
        native.set_parameter(ParameterId(0), 300.).unwrap();
        native.reset();
        let mut actual: Vec<_> = (0..8192)
            .map(|i| [(i as f32 * 0.2).sin() * 0.1, 0.])
            .collect();
        let mut expected = actual.clone();
        native.process(&mut expected);
        routing.process(&mut actual);
        assert_eq!(effect.sample_rate(), 96000);
        assert_eq!(actual, expected);
        let cancelled = Routing::new();
        cancelled.set(Some(rack.clone()), 44100); // cancelled preparation for another output
        effect.set(0, 800.).unwrap();
        native.set_parameter(ParameterId(0), 800.).unwrap();
        rack.publish(Plan::Component(id, effect.clone(), None));
        routing.set(Some(rack.clone()), 96000);
        actual.fill([0.1, 0.]);
        expected.clone_from(&actual);
        native.process(&mut expected);
        routing.process(&mut actual);
        assert_eq!(actual, expected);
        // Inserting another FX must prepare it for the active output, even if a cancelled
        // worker was the last one to register a sample rate on this rack.
        let fresh = ComponentEffect::prepare(effect.descriptor().clone(), 48000).unwrap();
        fresh.set(0, 800.).unwrap();
        rack.publish(Plan::Component(id, fresh.clone(), None));
        native.reset();
        actual.fill([0.1, 0.]);
        expected.clone_from(&actual);
        native.process(&mut expected);
        routing.process(&mut actual);
        assert_eq!(fresh.sample_rate(), 96000);
        assert_eq!(actual, expected);
    }
}
