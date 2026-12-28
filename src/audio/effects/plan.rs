use super::ComponentEffect;
use super::Effect;
use super::convolver::{Cabinet, StreamDsp};
use crate::audio::analyzer::tap::Tap;
use crate::audio::vst3::TransportContext;
use elevate::musical::fx::{FxChain, FxId, FxKind, FxNode, SidechainSource};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
pub(crate) enum Plan {
    Gain(f32),
    UtilityGain(FxId, f32),
    Cabinet(FxId, Cabinet, u64),
    BranchGain(FxId, f32),
    OutputTrim(FxId, Arc<AtomicU32>),
    Effect(FxId, Arc<Effect>, u32, Option<SidechainSource>),
    Delay(FxId, usize),
    Component(FxId, Arc<ComponentEffect>, Option<SidechainSource>),
    Analyzer(Arc<Tap>),
    Level(Arc<super::levels::Probe>),
    Observe(Box<Plan>),
    Serial(Vec<Plan>),
    Patched(Box<super::ports::Bay>, Vec<Plan>),
    Parallel(Vec<Plan>),
    // Low bits: cutoff in Hz. High bits: both bands (0), low band (1), high band (2).
    Crossover(FxId, AtomicU32, Vec<Plan>),
}
impl Plan {
    pub(crate) fn effect(id: FxId, effect: Arc<Effect>) -> Self {
        Self::effect_with_sidechain(id, effect, None)
    }
    pub(crate) fn effect_with_sidechain(
        id: FxId,
        effect: Arc<Effect>,
        sidechain: Option<SidechainSource>,
    ) -> Self {
        let latency = effect.editor.latency_samples();
        Self::Effect(id, effect, latency, sidechain)
    }

    pub(crate) fn has_track_sidechain(&self) -> bool {
        match self {
            Self::Effect(_, _, _, Some(SidechainSource::Track(_)))
            | Self::Component(_, _, Some(SidechainSource::Track(_))) => true,
            Self::Observe(plan) => plan.has_track_sidechain(),
            Self::Patched(_, nodes)
            | Self::Serial(nodes)
            | Self::Parallel(nodes)
            | Self::Crossover(_, _, nodes) => nodes.iter().any(Self::has_track_sidechain),
            _ => false,
        }
    }

    pub(super) fn latency_samples(&self) -> u64 {
        match self {
            Self::Effect(_, _, latency, _) => u64::from(*latency),
            Self::Component(_, effect, _) => effect.latency_samples(),
            Self::Delay(_, samples) => *samples as u64,
            Self::Patched(bay, _) => bay.latency,
            Self::Serial(nodes) => nodes.iter().map(Self::latency_samples).sum(),
            Self::Parallel(nodes) | Self::Crossover(_, _, nodes) => {
                nodes.iter().map(Self::latency_samples).max().unwrap_or(0)
            }
            _ => 0,
        }
    }

    pub(super) fn visit_delays(&self, visit: &mut impl FnMut(FxId, usize)) {
        match self {
            Self::Delay(id, length) => visit(*id, *length),
            Self::Patched(_, nodes)
            | Self::Serial(nodes)
            | Self::Parallel(nodes)
            | Self::Crossover(_, _, nodes) => {
                for node in nodes {
                    node.visit_delays(visit);
                }
            }
            Self::Observe(plan) => plan.visit_delays(visit),
            _ => {}
        }
    }

    pub(crate) fn set_band_monitor(
        &self,
        chain: &FxChain,
        solo: Option<FxId>,
        draft: Option<(FxId, u16)>,
    ) {
        let children = match self {
            Self::Crossover(id, control, branches) => {
                if let Some(FxNode {
                    kind:
                        FxKind::Crossover {
                            hz,
                            branches: model,
                        },
                    ..
                }) = chain.find(*id)
                {
                    let hz = draft.filter(|(cut, _)| cut == id).map_or(*hz, |(_, hz)| hz);
                    let side = solo
                        .and_then(|band| {
                            model.iter().position(|branch| branch.find(band).is_some())
                        })
                        .map_or(0, |i| i as u32 + 1);
                    control.store(u32::from(hz) | (side << 16), Ordering::Relaxed);
                }
                branches
            }
            Self::Patched(_, children) | Self::Parallel(children) | Self::Serial(children) => {
                children
            }
            Self::Observe(plan) => return plan.set_band_monitor(chain, solo, draft),
            _ => return,
        };
        for child in children {
            child.set_band_monitor(chain, solo, draft);
        }
    }

    pub(super) fn failed(&self) -> bool {
        match self {
            Self::Observe(plan) => plan.failed(),
            Self::Component(_, effect, _) => effect.failed(),
            Self::Effect(_, effect, _, _) => {
                effect.failed.load(std::sync::atomic::Ordering::Relaxed)
            }
            Self::Patched(_, nodes)
            | Self::Crossover(_, _, nodes)
            | Self::Parallel(nodes)
            | Self::Serial(nodes) => nodes.iter().any(Self::failed),
            _ => false,
        }
    }
    pub(super) fn hay_tail(&self, rate: u32, bpm: f64) -> u64 {
        let tail = |plan: &Plan| plan.hay_tail(rate, bpm);
        match self {
            Self::Component(_, fx, _) => fx.hay_tail(rate, bpm),
            Self::Patched(_, nodes) | Self::Serial(nodes) => {
                nodes.iter().map(tail).fold(0, u64::saturating_add)
            }
            Self::Crossover(_, _, nodes) | Self::Parallel(nodes) => {
                nodes.iter().map(tail).max().unwrap_or(0)
            }
            _ => 0,
        }
    }
    pub(super) fn tail_frames(&self) -> u64 {
        match self {
            Self::Cabinet(_, _, tail) => *tail,
            Self::Effect(_, effect, _, _) => effect.tail_frames,
            Self::Patched(_, nodes) | Self::Serial(nodes) => nodes
                .iter()
                .map(Self::tail_frames)
                .fold(0, u64::saturating_add),
            Self::Crossover(_, _, nodes) | Self::Parallel(nodes) => {
                nodes.iter().map(Self::tail_frames).max().unwrap_or(0)
            }
            _ => 0,
        }
    }
    /// Preparation and retirement run exclusively on the publisher, never in process.
    pub fn prepare_rate(&self, rate: u32) {
        match self {
            Self::Component(_, effect, _) => effect.prepare_rate(rate),
            Self::Observe(plan) => plan.prepare_rate(rate),
            Self::Patched(_, nodes)
            | Self::Crossover(_, _, nodes)
            | Self::Serial(nodes)
            | Self::Parallel(nodes) => {
                for node in nodes {
                    node.prepare_rate(rate);
                }
            }
            _ => {}
        }
    }
    #[cfg(test)]
    pub fn process(&self, frames: &mut [[f32; 2]], rate: u32) {
        self.process_timed_automated(
            frames,
            rate,
            None,
            &mut super::CrossoverHistory::new(),
            &StreamDsp::prepare(self, None, rate),
            None,
            None,
        );
    }
    pub(super) fn process_timed_automated(
        &self,
        frames: &mut [[f32; 2]],
        rate: u32,
        time: Option<TransportContext>,
        history: &mut super::CrossoverHistory,
        delays: &StreamDsp,
        automation: Option<super::FxAutomation<'_>>,
        sidechain: Option<super::SidechainInputs<'_>>,
    ) {
        self.run_io(
            frames, rate, time, history, delays, automation, sidechain, None,
        )
    }
    pub(super) fn run_io(
        &self,
        frames: &mut [[f32; 2]],
        rate: u32,
        time: Option<TransportContext>,
        history: &mut super::CrossoverHistory,
        delays: &StreamDsp,
        automation: Option<super::FxAutomation<'_>>,
        sidechain: Option<super::SidechainInputs<'_>>,
        mut ports: Option<&mut crate::audio::vst3::Aux>,
    ) {
        match self {
            Self::Patched(bay, nodes) => bay.process(
                nodes, frames, rate, time, history, delays, automation, sidechain,
            ),
            Self::Cabinet(id, _, _) => delays.convolve(*id, frames),
            Self::Delay(id, _) => delays.delays.process(*id, frames),
            Self::BranchGain(id, gain) => history.apply_branch_gain(*id, *gain, frames, rate),
            Self::OutputTrim(id, trim) => history.apply_output_trim(
                *id,
                f32::from_bits(trim.load(Ordering::Relaxed)),
                frames,
                rate,
            ),
            Self::Gain(gain) => {
                for f in frames {
                    f[0] *= gain;
                    f[1] *= gain;
                }
            }
            Self::UtilityGain(fx_id, base_gain) => {
                let bpm = time.map_or(120.0, |t| t.bpm);
                let gain = automation
                    .and_then(|(auto, beat, envs)| {
                        auto.evaluate_fx_param_modulated_with_envs(
                            *fx_id,
                            0,
                            beat,
                            bpm,
                            (*base_gain * 0.5).clamp(0.0, 1.0),
                            envs,
                        )
                    })
                    .map_or(*base_gain, |norm| (norm * 2.0).clamp(0.0, 2.0));
                for f in frames {
                    f[0] *= gain;
                    f[1] *= gain;
                }
            }
            Self::Effect(fx_id, effect, _, sc_src) => {
                if rate != effect.rate {
                    if let Some(aux) = ports {
                        aux.silence();
                    }
                    frames.fill([0.; 2]);
                    return;
                }
                let mut params = [(0u32, 0.0f64); 32];
                let bpm = time.map_or(120.0, |t| t.bpm);
                let count = automation.map_or(0, |(auto, beat, envs)| {
                    auto.collect_fx_params_modulated_with_envs(*fx_id, beat, bpm, envs, &mut params)
                });
                let sc_frames = sc_src.and_then(|src| sidechain.and_then(|s| s.resolve(src)));
                if ports.is_some() {
                    effect.process_pins(frames, time, &params[..count], sc_frames, ports);
                } else if time.is_some() || count > 0 || sc_frames.is_some() {
                    effect.process_timed_params_sidechain(
                        frames,
                        time,
                        &params[..count],
                        sc_frames,
                    );
                } else {
                    effect.process(frames);
                }
            }
            Self::Component(fx_id, effect, sc_src) => {
                // None means self-keyed. An explicitly routed but idle bus is silence.
                let sc_frames =
                    sc_src.map(|src| sidechain.and_then(|s| s.resolve(src)).unwrap_or(&[]));
                let (sc_frames, cv) = if let Some(aux) = ports {
                    let input = aux
                        .key
                        .as_ref()
                        .map(|key| &key[..frames.len()])
                        .or(sc_frames);
                    let out = aux.outputs.first_mut().map(|p| &mut p.data[..frames.len()]);
                    (input, out)
                } else {
                    (sc_frames, None)
                };
                effect.process_automated_sidechain(
                    frames,
                    rate,
                    automation.map(|(a, beat, envs)| (a, *fx_id, beat, envs)),
                    sc_frames,
                    time.map(|t| t.bpm),
                    time.filter(|t| t.playing).map(|t| t.beat()),
                    cv,
                );
            }
            Self::Analyzer(tap) => tap.capture(frames, rate),
            Self::Level(probe) => probe.capture(frames, rate),
            // Utility chains preserve their existing scalar output and ramp behavior.
            // Evaluating analysis taps on a copy avoids applying gain twice, even in the
            // block where the UI inserts or removes a Spectrum.
            Self::Observe(plan) => {
                for (index, block) in frames.chunks(512).enumerate() {
                    let mut copy = [[0.; 2]; 512];
                    copy[..block.len()].copy_from_slice(block);
                    plan.process_timed_automated(
                        &mut copy[..block.len()],
                        rate,
                        time.map(|time| time.offset(index * 512)),
                        history,
                        delays,
                        automation,
                        sidechain.map(|s| s.subslice(index * 512, block.len())),
                    );
                }
            }
            Self::Crossover(id, hz, nodes) => {
                let [low, high] = nodes.as_slice() else {
                    return;
                };
                let setting = hz.load(Ordering::Relaxed);
                history.process(
                    *id,
                    setting as u16,
                    setting >> 16,
                    low,
                    high,
                    frames,
                    rate,
                    time,
                    delays,
                    automation,
                    sidechain,
                );
            }
            Self::Serial(nodes) => {
                for node in nodes {
                    node.run_io(
                        frames,
                        rate,
                        time,
                        history,
                        delays,
                        automation,
                        sidechain,
                        ports.as_deref_mut(),
                    );
                }
            }
            Self::Parallel(nodes) if nodes.is_empty() => {}
            Self::Parallel(nodes) => {
                for (index, block) in frames.chunks_mut(512).enumerate() {
                    let mut input = [[0.; 2]; 512];
                    input[..block.len()].copy_from_slice(block);
                    block.fill([0.; 2]);
                    let sc = sidechain.map(|s| s.subslice(index * 512, block.len()));
                    for node in nodes {
                        let mut branch = input;
                        node.process_timed_automated(
                            &mut branch[..block.len()],
                            rate,
                            time.map(|time| time.offset(index * 512)),
                            history,
                            delays,
                            automation,
                            sc,
                        );
                        for (out, value) in block.iter_mut().zip(branch) {
                            out[0] += value[0];
                            out[1] += value[1];
                        }
                    }
                }
            }
        }
    }
}
