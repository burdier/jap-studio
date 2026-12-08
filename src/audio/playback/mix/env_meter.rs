//! Real-time stack-allocated envelope-follower bank and UI telemetry publisher.
use super::super::super::effects::SidechainInputs;
use elevate::musical::{
    env_follower::{CompiledEnvFollower, EnvDetector, EnvInputSource, EnvLevelMap, MAX_TRACK_ENVS},
    fx::SidechainSource,
};
use std::sync::atomic::{AtomicU32, Ordering};

pub(super) type EnvMeterSlot = (AtomicU32, AtomicU32, AtomicU32);

pub(super) struct TrackEnvState {
    detectors: [(u32, EnvDetector); MAX_TRACK_ENVS],
    telemetry: [(u32, f32, f32); MAX_TRACK_ENVS],
    pub last_envs: EnvLevelMap,
}

impl Default for TrackEnvState {
    fn default() -> Self {
        Self {
            detectors: [(0, EnvDetector::default()); MAX_TRACK_ENVS],
            telemetry: [(0, 0.0, 0.0); MAX_TRACK_ENVS],
            last_envs: EnvLevelMap::EMPTY,
        }
    }
}

impl TrackEnvState {
    fn detector_slot(&mut self, id: u32, followers: &[CompiledEnvFollower]) -> usize {
        if let Some(idx) = self
            .detectors
            .iter()
            .position(|&(slot_id, _)| slot_id == id)
        {
            return idx;
        }
        let idx = self
            .detectors
            .iter()
            .position(|&(slot_id, _)| slot_id == 0 || !followers.iter().any(|f| f.id.0 == slot_id))
            .unwrap_or(0);
        self.detectors[idx] = (id, EnvDetector::default());
        idx
    }

    /// Evaluates external-source followers (Drums / another Track) once before instrument render.
    pub(super) fn eval_external(
        &mut self,
        followers: &[CompiledEnvFollower],
        sidechain: Option<SidechainInputs<'_>>,
        rate: u32,
    ) {
        if followers.is_empty() {
            return;
        }
        let count = followers.len().min(MAX_TRACK_ENVS);
        let active = &followers[..count];
        for (slot_idx, env) in active.iter().enumerate() {
            let src = match env.input {
                EnvInputSource::SelfTrack => continue,
                EnvInputSource::Drums => SidechainSource::Drums,
                EnvInputSource::Track(id) => SidechainSource::Track(id),
            };
            let frames = sidechain.and_then(|s| s.resolve(src)).unwrap_or(&[]);
            let det_idx = self.detector_slot(env.id.0, active);
            let (level, peak) = self.detectors[det_idx].1.process_block(
                frames,
                rate,
                env.gain,
                env.rise_ms,
                env.fall_ms,
            );
            self.last_envs.set(env.id, level);
            self.telemetry[slot_idx] = (env.id.0, level, peak);
        }
    }

    /// Evaluates remaining followers (`SelfTrack`, and external if not already run) and publishes atomics.
    pub(super) fn eval_bus_and_publish(
        &mut self,
        followers: &[CompiledEnvFollower],
        bus: &[[f32; 2]],
        sidechain: Option<SidechainInputs<'_>>,
        rate: u32,
        external_done: bool,
        meters: &[EnvMeterSlot; MAX_TRACK_ENVS],
    ) {
        if followers.is_empty() {
            self.last_envs = EnvLevelMap::EMPTY;
            clear_meters(meters);
            return;
        }
        let count = followers.len().min(MAX_TRACK_ENVS);
        let active = &followers[..count];
        let mut envs = EnvLevelMap::EMPTY;
        for (slot_idx, env) in active.iter().enumerate() {
            let (level, peak) = match env.input {
                EnvInputSource::SelfTrack => {
                    let det_idx = self.detector_slot(env.id.0, active);
                    self.detectors[det_idx].1.process_block(
                        bus,
                        rate,
                        env.gain,
                        env.rise_ms,
                        env.fall_ms,
                    )
                }
                EnvInputSource::Drums | EnvInputSource::Track(_) if external_done => {
                    let prev = self.telemetry[slot_idx];
                    if prev.0 == env.id.0 {
                        (prev.1, prev.2)
                    } else {
                        (self.last_envs.get(env.id), 0.0)
                    }
                }
                EnvInputSource::Drums => {
                    let frames = sidechain
                        .and_then(|s| s.resolve(SidechainSource::Drums))
                        .unwrap_or(&[]);
                    let det_idx = self.detector_slot(env.id.0, active);
                    self.detectors[det_idx].1.process_block(
                        frames,
                        rate,
                        env.gain,
                        env.rise_ms,
                        env.fall_ms,
                    )
                }
                EnvInputSource::Track(id) => {
                    let frames = sidechain
                        .and_then(|s| s.resolve(SidechainSource::Track(id)))
                        .unwrap_or(&[]);
                    let det_idx = self.detector_slot(env.id.0, active);
                    self.detectors[det_idx].1.process_block(
                        frames,
                        rate,
                        env.gain,
                        env.rise_ms,
                        env.fall_ms,
                    )
                }
            };
            envs.set(env.id, level);
            self.telemetry[slot_idx] = (env.id.0, level, peak);
            meters[slot_idx].0.store(env.id.0, Ordering::Relaxed);
            meters[slot_idx].1.store(level.to_bits(), Ordering::Relaxed);
            meters[slot_idx].2.store(peak.to_bits(), Ordering::Relaxed);
        }
        self.last_envs = envs;
        for slot in &meters[count..] {
            slot.0.store(0, Ordering::Relaxed);
            slot.1.store(0, Ordering::Relaxed);
            slot.2.store(0, Ordering::Relaxed);
        }
    }
}

pub(super) fn clear_meters(meters: &[EnvMeterSlot; MAX_TRACK_ENVS]) {
    for slot in meters {
        slot.0.store(0, Ordering::Relaxed);
        slot.1.store(0, Ordering::Relaxed);
        slot.2.store(0, Ordering::Relaxed);
    }
}
