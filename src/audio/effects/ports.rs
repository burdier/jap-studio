//! Port layouts and prepared, feed-forward rack wiring. No bus discovery on the callback.
use super::{CrossoverHistory, Effect, FxAutomation, Plan, SidechainInputs, convolver::StreamDsp};
use crate::audio::vst3::{Aux, Bus, Channel, TransportContext};
use elevate::musical::{
    fx::{
        FxChain, FxId, FxKind,
        wiring::{Cable, INPUT, OUTPUT, Pin, Wiring},
    },
    track::TrackDevice,
};
use std::{
    cell::UnsafeCell,
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(crate) struct Layout {
    pub buses: Vec<[Vec<Bus>; 2]>,
    // Only native Lab modules use mono CV on bus 1. Never infer it from a VST port name.
    cv_ports: Vec<[bool; 2]>,
    cv_driven: Vec<bool>,
}
fn cv(name: &str) -> Bus {
    Bus {
        channels: 1,
        sidechain: false,
        ..stereo(1, name)
    }
}
fn stereo(index: u8, name: &str) -> Bus {
    Bus {
        index,
        channels: 2,
        name: name.into(),
        auxiliary: index > 0,
        sidechain: index > 0,
    }
}
impl Layout {
    pub fn new(chain: &FxChain, effects: &BTreeMap<FxId, Arc<Effect>>) -> Self {
        let mut cv_driven = vec![false; chain.nodes().len()];
        let mut control = vec![[false; 2]; chain.nodes().len()];
        let nodes = chain
            .nodes()
            .iter()
            .enumerate()
            .map(|(i, n)| {
                if let Some(fx) = effects.get(&n.id) {
                    return fx.buses.clone();
                }
                let mut ins = vec![stereo(0, "Main")];
                let mut outs = vec![stereo(0, "Main")];
                if let FxKind::Effect {
                    plugin_id: TrackDevice::Hay { catalog_id },
                    ..
                } = &n.kind
                {
                    match catalog_id.as_str() {
                        "hay.fx.compressor" | "hay.fx.lab440_auto_filter" => {
                            ins.push(stereo(1, "Sidechain"))
                        }
                        "hay.fx.lab_drive" => ins.push(cv("Drive CV")),
                        "hay.fx.lab440_bjt" => ins.push(cv("Cut CV")),
                        "hay.fx.lab440_cap_osc" => ins.push(cv("Amp CV")),
                        "hay.fx.lab440_follower" | "hay.fx.lab440_rc_env" => {
                            outs.push(cv("Env CV"))
                        }
                        "hay.fx.lab440_slew" => {
                            ins.push(cv("In CV"));
                            outs.push(cv("Out CV"));
                        }
                        _ => {}
                    }
                    cv_driven[i] = matches!(
                        catalog_id.as_str(),
                        "hay.fx.lab440_cap_osc" | "hay.fx.lab440_slew"
                    );
                    control[i] = [ins.get(1).is_some_and(|b| !b.sidechain), outs.len() > 1];
                }
                [ins, outs]
            })
            .collect();
        Self {
            buses: nodes,
            cv_ports: control,
            cv_driven,
        }
    }
    pub fn serial(&self) -> Wiring {
        Wiring::serial(
            &self
                .buses
                .iter()
                .map(|b| (b[0][0].channels, b[1][0].channels))
                .collect::<Vec<_>>(),
        )
    }
    pub fn check(&self, w: &Wiring) -> Result<Vec<u8>, String> {
        let order = w.signal_order_with(self.buses.len(), |Pin(node, bus, _)| {
            bus == 1 && node != OUTPUT && self.cv_driven[node as usize - 1]
        })?;
        let cv = |Pin(node, bus, _): Pin, dir: usize| {
            bus == 1 && !matches!(node, INPUT | OUTPUT) && self.cv_ports[node as usize - 1][dir]
        };
        for &Cable(a, b) in &w.0 {
            for (Pin(i, bus, ch), dir) in [(a, 1), (b, 0)] {
                if !matches!(i, INPUT | OUTPUT)
                    && !self.buses[i as usize - 1][dir]
                        .iter()
                        .any(|p| p.index == bus && ch < p.channels)
                {
                    return Err("ports.missing".into());
                }
            }
            if cv(a, 1) != cv(b, 0) {
                return Err("ports.cv".into());
            }
        }
        Ok(order)
    }
}

type Samples = Box<[f32; 512]>;
struct Link {
    signal: usize,
    channel: usize,
    gain: f32,
    ring: Vec<f32>,
    cursor: usize,
}
struct Stage {
    links: Vec<Link>,
    outputs: Vec<(usize, usize)>,
    mono: bool,
    aux: Aux,
    pass_ports: bool,
}
struct Work {
    signals: Vec<Samples>,
    stages: Vec<Stage>,
}
pub(crate) struct Bay {
    pub latency: u64,
    active: AtomicBool,
    work: UnsafeCell<Work>,
}
// One callback owns all scratch and delay memory until it releases active.
unsafe impl Sync for Bay {}
fn channel(p: Pin, aux: &mut Vec<Channel>) -> usize {
    if p.1 == 0 {
        return p.2 as usize;
    }
    if let Some(i) = aux.iter().position(|c| c.bus == p.1 && c.channel == p.2) {
        return i + 2;
    }
    aux.push(Channel {
        bus: p.1,
        channel: p.2,
        data: Box::new([0.; 512]),
    });
    aux.len() + 1
}
pub(super) fn compile(
    chain: &FxChain,
    effects: &BTreeMap<FxId, Arc<Effect>>,
    plans: Vec<Plan>,
    w: &Wiring,
) -> Result<Plan, String> {
    let layout = Layout::new(chain, effects);
    let order = layout.check(w)?;
    let mut plans: Vec<_> = plans.into_iter().map(Some).collect();
    let mut sorted = Vec::new();
    let mut signals = BTreeMap::from([(Pin(INPUT, 0, 0), 0), (Pin(INPUT, 0, 1), 1)]);
    let mut latency = [0u64; 256];
    let mut space = 0;
    let mut stages = Vec::new();
    // Always finish with an output mix, even when it has zero inputs.
    // Otherwise the last processor's scratch buffer leaks into the speakers.
    let processors = order.into_iter().filter(|&id| id != INPUT && id != OUTPUT);
    for id in processors.chain([OUTPUT]) {
        let incoming: Vec<_> =
            w.0.iter()
                .filter(|l| l.1.0 == id && signals.contains_key(&l.0))
                .collect();
        let arrival = incoming
            .iter()
            .map(|l| latency[l.0.0 as usize])
            .max()
            .unwrap_or(0);
        let mut aux = Aux::default();
        let mut links = Vec::new();
        for &&Cable(src, dest) in &incoming {
            let delay = arrival - latency[src.0 as usize];
            space += delay;
            if space > 4 * 1024 * 1024 {
                return Err("ports.limit".into());
            }
            links.push(Link {
                signal: signals[&src],
                channel: channel(dest, &mut aux.inputs),
                gain: 1. / incoming.iter().filter(|l| l.1 == dest).count() as f32,
                ring: vec![0.; delay as usize],
                cursor: 0,
            });
        }
        let mut outputs = Vec::new();
        for &Cable(src, _) in w.0.iter().filter(|l| l.0.0 == id) {
            let slot = signals.len();
            if let std::collections::btree_map::Entry::Vacant(e) = signals.entry(src) {
                e.insert(slot);
                outputs.push((slot, channel(src, &mut aux.outputs)));
            }
        }
        let mut mono = false;
        let mut pass_ports = false;
        if id != OUTPUT {
            let index = id as usize - 1;
            let plan = plans[index].take().ok_or("ports.invalid")?;
            mono = layout.buses[index][0][0].channels == 1;
            pass_ports = matches!(chain.nodes()[index].kind, FxKind::Effect { .. });
            // An attached but unpowered key is silence. Falling back to self-key
            // here would unexpectedly reopen the filter when the source is unplugged.
            if !effects.contains_key(&chain.nodes()[index].id)
                && w.0.iter().any(|c| c.1.0 == id && c.1.1 != 0)
            {
                aux.key = Some(Box::new([[0.; 2]; 512]));
            }
            latency[id as usize] = arrival + plan.latency_samples();
            sorted.push(plan);
        } else {
            latency[OUTPUT as usize] = arrival;
        }
        stages.push(Stage {
            links,
            outputs,
            mono,
            aux,
            pass_ports,
        });
    }
    let work = Work {
        signals: (0..signals.len()).map(|_| Box::new([0.; 512])).collect(),
        stages,
    };
    Ok(Plan::Patched(
        Box::new(Bay {
            latency: latency[OUTPUT as usize],
            active: AtomicBool::new(false),
            work: UnsafeCell::new(work),
        }),
        sorted,
    ))
}
impl Bay {
    pub(super) fn process(
        &self,
        nodes: &[Plan],
        frames: &mut [[f32; 2]],
        rate: u32,
        time: Option<TransportContext>,
        history: &mut CrossoverHistory,
        delays: &StreamDsp,
        automation: Option<FxAutomation<'_>>,
        sidechain: Option<SidechainInputs<'_>>,
    ) {
        if self.active.swap(true, Ordering::Acquire) {
            frames.fill([0.; 2]);
            return;
        }
        let Work { signals, stages } = unsafe { &mut *self.work.get() };
        for (piece, block) in frames.chunks_mut(512).enumerate() {
            let len = block.len();
            for (i, f) in block.iter().enumerate() {
                signals[0][i] = f[0];
                signals[1][i] = f[1];
            }
            for (idx, stage) in stages.iter_mut().enumerate() {
                block.fill([0.; 2]);
                for port in stage
                    .aux
                    .inputs
                    .iter_mut()
                    .chain(stage.aux.outputs.iter_mut())
                {
                    port.data[..len].fill(0.);
                }
                for link in &mut stage.links {
                    let from = &signals[link.signal];
                    for i in 0..len {
                        let mut v = from[i] * link.gain;
                        if !link.ring.is_empty() {
                            std::mem::swap(&mut v, &mut link.ring[link.cursor]);
                            link.cursor += 1;
                            if link.cursor == link.ring.len() {
                                link.cursor = 0;
                            }
                        }
                        if link.channel < 2 {
                            block[i][link.channel] += v;
                        } else {
                            stage.aux.inputs[link.channel - 2].data[i] += v;
                        }
                    }
                }
                if stage.mono {
                    for f in block.iter_mut() {
                        f[1] = f[0];
                    }
                }
                if let Some(key) = &mut stage.aux.key {
                    key[..len].fill([0.; 2]);
                    for port in &stage.aux.inputs {
                        for (f, v) in key[..len].iter_mut().zip(port.data.iter()) {
                            f[port.channel as usize] = *v;
                        }
                    }
                }
                if let Some(node) = nodes.get(idx) {
                    node.run_io(
                        block,
                        rate,
                        time.map(|t| t.offset(piece * 512)),
                        history,
                        delays,
                        automation,
                        sidechain.map(|s| s.subslice(piece * 512, len)),
                        stage.pass_ports.then_some(&mut stage.aux),
                    );
                }
                for &(slot, ch) in &stage.outputs {
                    if ch < 2 {
                        for (i, f) in block.iter().enumerate() {
                            signals[slot][i] = f[ch];
                        }
                    } else {
                        signals[slot][..len]
                            .copy_from_slice(&stage.aux.outputs[ch - 2].data[..len]);
                    }
                }
            }
        }
        self.active.store(false, Ordering::Release);
    }
}
