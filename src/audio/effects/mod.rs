//! Immutable FX plan published outside RT; independent instances per FxId.
#[cfg(test)]
mod sleep_bench;

#[cfg(test)]
thread_local! {
    static SLEEP_DISABLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// Only the A/B tests can disable the fast path. No TLS access in the DAW.
#[inline]
fn sleep_enabled() -> bool {
    #[cfg(test)]
    return !SLEEP_DISABLED.get();
    #[cfg(not(test))]
    true
}

mod compiler;
mod component;
mod convolver;
mod crossover;
pub(super) use crossover::CrossoverHistory;
mod pdc;
pub(crate) use pdc::DelayLine as CompensationDelay;
pub(crate) mod levels;
mod plan;
pub(crate) mod ports;

use super::publication::Publication;
use super::vst3::{EditorHandle, TransportContext, VstEngine};
pub(crate) use compiler::{compile, compile_live, contains_vst, needs_rack};
pub(crate) use component::ComponentEffect;
pub(crate) use plan::Plan;
use std::{
    cell::UnsafeCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

/// Automation + envelope-follower state passed into RT FX evaluation without allocations.
pub(crate) type FxAutomation<'a> = (
    &'a elevate::musical::track_automation::TrackAutomation,
    f64,
    &'a elevate::musical::env_follower::EnvLevelMap,
);

/// Read-only view of already-rendered buses for sidechain routing with zero RT allocations.
#[derive(Clone, Copy, Default)]
pub(crate) struct SidechainInputs<'a> {
    pub drums: Option<&'a [[f32; 2]]>,
    pub tracks: &'a [(elevate::musical::track::TrackId, Box<[[f32; 2]; 256]>)],
    pub offset: usize,
    pub len: usize,
}
impl<'a> SidechainInputs<'a> {
    pub fn resolve(&self, source: elevate::musical::fx::SidechainSource) -> Option<&'a [[f32; 2]]> {
        let slice = match source {
            elevate::musical::fx::SidechainSource::Drums => self.drums?,
            elevate::musical::fx::SidechainSource::Track(id) => self
                .tracks
                .iter()
                .find(|(tid, _)| *tid == id)
                .map(|(_, buf)| buf.as_slice())?,
        };
        let end = self.offset.saturating_add(self.len).min(slice.len());
        (self.offset < end).then(|| &slice[self.offset..end])
    }
    pub fn subslice(&self, rel_offset: usize, len: usize) -> Self {
        Self {
            drums: self.drums,
            tracks: self.tracks,
            offset: self.offset.saturating_add(rel_offset),
            len: len.min(self.len.saturating_sub(rel_offset)),
        }
    }
}

pub(crate) struct Effect {
    pub buses: [Vec<super::vst3::Bus>; 2],
    engine: UnsafeCell<VstEngine>,
    busy: AtomicBool,
    pub failed: AtomicBool,
    reported: AtomicBool,
    pub editor: EditorHandle,
    pub rate: u32,
    pub name: String,
    pub tail_frames: u64,
}
// Only process accesses the engine via wait-free CAS exclusion; the editor owns
// its own thread. The UI never reads or writes the processor or its buffers.
unsafe impl Send for Effect {}
unsafe impl Sync for Effect {}
impl Effect {
    pub(crate) fn take_failure(&self) -> bool {
        self.failed.load(Ordering::Acquire) && !self.reported.swap(true, Ordering::AcqRel)
    }
    pub(crate) fn has_sidechain(&self) -> bool {
        self.buses[0].iter().any(|b| b.sidechain)
    }

    pub fn prepare(
        path: &std::path::Path,
        class: &str,
        config: &super::device::AudioConfig,
    ) -> Result<Arc<Self>, String> {
        let device = config.device(false)?;
        let setup = super::output::choose_output_config(&device, config)?;
        Self::load(path, class, setup.config.sample_rate)
    }
    pub fn restore_project(
        path: std::path::PathBuf,
        class: String,
        preset: elevate::musical::fx::VstPreset,
        config: &super::device::AudioConfig,
    ) -> Result<Arc<Self>, String> {
        let device = config.device(false)?;
        let rate = super::output::choose_output_config(&device, config)?
            .config
            .sample_rate;
        let state = super::vst3::PluginState::from_effect_preset(path, class, &preset)?;
        let effect = Self::from_engine(state.instantiate(rate)?, rate);
        effect.editor.watch_state(Some(preset))?;
        Ok(effect)
    }
    pub fn load(path: &std::path::Path, class: &str, rate: u32) -> Result<Arc<Self>, String> {
        let engine = VstEngine::load_effect(path, rate, class)?;
        Ok(Self::from_engine(engine, rate))
    }
    pub fn from_engine(engine: VstEngine, rate: u32) -> Arc<Self> {
        Arc::new(Self {
            tail_frames: engine.effect_tail_frames(rate),
            name: engine.name.clone(),
            editor: engine.editor.clone(),
            buses: engine.buses(),
            engine: UnsafeCell::new(engine),
            busy: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            reported: AtomicBool::new(false),
            rate,
        })
    }
    pub fn process(&self, frames: &mut [[f32; 2]]) {
        self.process_timed(frames, None);
    }
    pub fn process_timed(&self, frames: &mut [[f32; 2]], time: Option<TransportContext>) {
        self.process_timed_params(frames, time, &[]);
    }
    pub fn process_timed_params(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
    ) {
        self.process_timed_params_sidechain(frames, time, params, None);
    }
    pub fn process_timed_params_sidechain(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
        sidechain: Option<&[[f32; 2]]>,
    ) {
        self.process_pins(frames, time, params, sidechain, None)
    }
    fn process_pins(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        params: &[(u32, f64)],
        sidechain: Option<&[[f32; 2]]>,
        pins: Option<&mut super::vst3::Aux>,
    ) {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            // Another live route owns this instance for this block only.
            // Do not latch a plug-in failure on a temporary busy lease.
            if let Some(aux) = pins {
                aux.silence();
            }
            frames.fill([0.; 2]);
            return;
        }
        let engine = unsafe { &mut *self.engine.get() };
        if let Some(aux) = pins {
            engine.process_pins(frames, time, params, sidechain, aux);
        } else if time.is_some() || !params.is_empty() || sidechain.is_some() {
            engine.process_effect_timed_params_sidechain(frames, time, params, sidechain);
        } else {
            engine.process_effect(frames);
        }
        if engine.failed {
            self.failed.store(true, Ordering::Relaxed);
        }
        self.busy.store(false, Ordering::Release);
    }
}
// The rack publishes the plan and its matching delay memory as a single version
// per stream. Recompiling a fader preserves pending samples in that branch.
struct StreamPlan {
    plan: Arc<Plan>,
    delays: convolver::StreamDsp,
}
struct RackStream {
    rack: Arc<Rack>,
    rate: u32,
    current: Publication<StreamPlan>,
}
pub(crate) struct Rack {
    streams: std::sync::Mutex<Vec<std::sync::Weak<RackStream>>>,
    plan: Publication<Arc<Plan>>,
    has_track_sidechain: AtomicBool,
    pub rate: u32,
}
impl Rack {
    pub fn new(plan: Plan, rate: u32) -> Arc<Self> {
        let has_track_sc = plan.has_track_sidechain();
        Arc::new(Self {
            streams: std::sync::Mutex::new(Vec::new()),
            plan: Publication::new(Arc::new(plan)),
            has_track_sidechain: AtomicBool::new(has_track_sc),
            rate,
        })
    }
    pub fn has_track_sidechain(&self) -> bool {
        self.has_track_sidechain.load(Ordering::Acquire)
    }
    pub fn latency_samples(&self) -> u64 {
        self.plan.read(|plan| plan.latency_samples())
    }
    pub fn hay_tail(&self, rate: u32, bpm: f64) -> u64 {
        self.plan.read(|plan| plan.hay_tail(rate, bpm))
    }
    pub fn tail_frames(&self) -> u64 {
        self.plan.read(|plan| plan.tail_frames())
    }
    pub fn failed(&self) -> bool {
        self.plan.read(|plan| plan.failed())
    }
    pub fn set_band_monitor(
        &self,
        chain: &elevate::musical::fx::FxChain,
        solo: Option<elevate::musical::fx::FxId>,
        draft: Option<(elevate::musical::fx::FxId, u16)>,
    ) {
        self.plan
            .read(|plan| plan.set_band_monitor(chain, solo, draft));
    }
    pub fn publish(&self, plan: Plan) {
        let mut streams = self.streams.lock().unwrap();
        let has_track_sc = plan.has_track_sidechain();
        let plan = Arc::new(plan);
        streams.retain(|weak| {
            let Some(stream) = weak.upgrade() else {
                return false;
            };
            plan.prepare_rate(stream.rate);
            let delays = stream
                .current
                .read(|old| convolver::StreamDsp::prepare(&plan, Some(&old.delays), stream.rate));
            stream.current.publish(StreamPlan {
                plan: plan.clone(),
                delays,
            });
            true
        });
        self.has_track_sidechain
            .store(has_track_sc, Ordering::Release);
        self.plan.publish(plan);
    }
    fn subscribe(self: &Arc<Self>, rate: u32) -> Arc<RackStream> {
        let mut streams = self.streams.lock().unwrap();
        let plan = self.plan.read(Arc::clone);
        plan.prepare_rate(rate);
        let delays = convolver::StreamDsp::prepare(&plan, None, rate);
        let stream = Arc::new(RackStream {
            rack: self.clone(),
            rate,
            current: Publication::new(StreamPlan { plan, delays }),
        });
        streams.retain(|weak| weak.strong_count() > 0);
        streams.push(Arc::downgrade(&stream));
        stream
    }
}
/// Each source receives its own routing; never drops plans or plugins during process.
pub(crate) struct Routing(Publication<Option<Arc<RackStream>>>);
impl Routing {
    pub fn new() -> Self {
        Self(Publication::new(None))
    }
    /// Consecutive render plans of the same track never process concurrently.
    /// Keep its pending samples unless set() changes the rack or sample rate.
    pub fn successor(&self) -> Self {
        Self(Publication::new(self.0.read(Clone::clone)))
    }
    pub fn tail_frames(&self) -> u64 {
        self.0.read(|stream| {
            stream
                .as_ref()
                .map_or(0, |stream| stream.rack.tail_frames())
        })
    }
    pub fn set(&self, rack: Option<Arc<Rack>>, rate: u32) {
        let same = self.0.read(|old| match (old, &rack) {
            (None, None) => true,
            (Some(a), Some(b)) => a.rate == rate && Arc::ptr_eq(&a.rack, b),
            _ => false,
        });
        if !same {
            self.0.publish(rack.map(|rack| rack.subscribe(rate)));
        }
    }
    #[cfg(test)]
    pub fn process(&self, frames: &mut [[f32; 2]]) {
        self.process_timed(frames, None, &mut CrossoverHistory::new());
    }
    pub fn process_timed(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        history: &mut CrossoverHistory,
    ) {
        self.process_timed_automated(frames, time, history, None);
    }
    pub fn has_track_sidechain(&self) -> bool {
        self.0.read(|stream| {
            stream
                .as_ref()
                .is_some_and(|stream| stream.rack.has_track_sidechain())
        })
    }
    pub fn process_timed_automated(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        history: &mut CrossoverHistory,
        automation: Option<FxAutomation<'_>>,
    ) {
        self.process_timed_automated_sidechain(frames, time, history, automation, None);
    }
    pub fn process_timed_automated_sidechain(
        &self,
        frames: &mut [[f32; 2]],
        time: Option<TransportContext>,
        history: &mut CrossoverHistory,
        automation: Option<FxAutomation<'_>>,
        sidechain: Option<SidechainInputs<'_>>,
    ) {
        self.0.read(|stream| {
            if let Some(stream) = stream {
                if stream.rack.rate == 0 || stream.rack.rate == stream.rate {
                    stream.current.read(|current| {
                        current.plan.process_timed_automated(
                            frames,
                            stream.rate,
                            time,
                            history,
                            &current.delays,
                            automation,
                            sidechain,
                        )
                    });
                } else {
                    frames.fill([0.; 2]);
                }
            }
        });
    }
}

#[cfg(test)]
#[test]
fn split_sidechain_stays_inside_parent_window() {
    let drums = [[0.05; 2]; 16];
    let key = SidechainInputs {
        drums: Some(&drums),
        tracks: &[],
        offset: 3,
        len: 6,
    };
    let src = elevate::musical::fx::SidechainSource::Drums;
    assert_eq!(key.subslice(4, 32).resolve(src).unwrap().len(), 2);
    assert!(key.subslice(usize::MAX, 1).resolve(src).is_none());
}
