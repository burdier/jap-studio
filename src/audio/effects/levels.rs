//! Passive live meters. Only the audio plan writes peaks and energy. One UI reader
//! drains peaks for both the docked and detached views, retaining brief overloads.
use super::Plan;
use elevate::musical::fx::{FxChain, FxId, FxNode};
use std::{
    collections::BTreeMap,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

#[derive(Default)]
pub(crate) struct Probe {
    peaks: [AtomicU32; 2],
    power: AtomicU32,
}

impl Probe {
    pub(super) fn capture(&self, frames: &[[f32; 2]], rate: u32) {
        if frames.is_empty() {
            return;
        }
        let mut peaks = [0.0_f32; 2];
        let mut energy = 0.0;
        for &[l, r] in frames {
            peaks[0] = peaks[0].max(l.abs());
            peaks[1] = peaks[1].max(r.abs());
            energy += l * l + r * r;
        }
        // Non-finite samples are a fault, never a plausible meter reading.
        if !energy.is_finite() {
            peaks = [f32::INFINITY; 2];
            energy = 0.0;
        }
        let n = frames.len() as f32;
        let mean = energy / (2.0 * n);
        let old = f32::from_bits(self.power.load(Relaxed));
        let weight = n / (n + 0.300 * rate as f32);
        self.power
            .store((old + weight * (mean - old)).max(0.).to_bits(), Relaxed);
        // Positive float bit patterns preserve order. No per-sample atomics.
        for (dst, value) in self.peaks.iter().zip(peaks) {
            dst.fetch_max(value.to_bits(), Relaxed);
        }
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Level {
    pub peak: [f32; 2],
    pub hold: [f32; 2],
    pub rms: f32,
}
impl Level {
    pub fn max(&self) -> f32 {
        self.hold[0].max(self.hold[1])
    }
}

#[derive(Default)]
struct Meter {
    probe: Arc<Probe>,
    readout: Level,
}
impl Meter {
    fn poll(&mut self, decay: f32) {
        let mut active = false;
        for i in 0..2 {
            let p = f32::from_bits(self.probe.peaks[i].swap(0, Relaxed));
            active |= p != 0.0;
            self.readout.hold[i] = self.readout.hold[i].max(p);
            let old = self.readout.peak[i];
            self.readout.peak[i] = p.max(if old.is_finite() { old * decay } else { 0.0 });
        }
        self.readout.rms = if active {
            f32::from_bits(self.probe.power.load(Relaxed)).sqrt()
        } else {
            self.readout.rms * decay
        };
    }
    fn reset(&mut self) {
        self.probe.peaks.iter().for_each(|p| {
            p.swap(0, Relaxed);
        });
        self.readout.hold = [0.; 2];
    }
}

#[derive(Default)]
pub(crate) struct Stage {
    input: Meter,
    output: Meter,
}
impl Stage {
    pub(super) fn wrap(&self, processor: Plan) -> Plan {
        Plan::Serial(vec![
            Plan::Level(self.input.probe.clone()),
            processor,
            Plan::Level(self.output.probe.clone()),
        ])
    }
    pub fn read(&self) -> (Level, Level) {
        (self.input.readout, self.output.readout)
    }
    pub fn reset(&mut self) {
        self.input.reset();
        self.output.reset();
    }
    fn poll(&mut self, decay: f32) {
        self.input.poll(decay);
        self.output.poll(decay);
    }
}

#[derive(Default)]
pub(crate) struct Bank {
    pub rack: Stage,
    pub devices: BTreeMap<FxId, Stage>,
}
impl Bank {
    pub fn new(chain: &FxChain) -> Self {
        fn collect(bank: &mut Bank, nodes: &[FxNode]) {
            for node in nodes.iter().filter(|n| n.enabled) {
                bank.devices.insert(node.id, Stage::default());
                if let Some(children) = node.children() {
                    collect(bank, children);
                }
            }
        }
        let mut bank = Bank::default();
        collect(&mut bank, chain.nodes());
        bank
    }
    pub fn poll(&mut self, decay: f32) {
        self.rack.poll(decay);
        for stage in self.devices.values_mut() {
            stage.poll(decay);
        }
    }
    pub fn reset(&mut self) {
        self.rack.reset();
        for stage in self.devices.values_mut() {
            stage.reset();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{fx::FxKind, track::TrackDevice};
    fn utility(gain: f32) -> FxNode {
        FxNode::new(
            "Gain",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.utility".into(),
                },
                parameters: [(0, gain)].into(),
            },
        )
    }

    fn live(nodes: Vec<FxNode>) -> (Plan, Bank) {
        let chain = FxChain::restore(nodes).unwrap();
        super::super::compile_live(
            &chain,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            48000,
        )
        .unwrap()
    }

    #[test]
    fn hidden_over_survives_silence_and_scalar_is_applied_only_once() {
        let first = utility(2.);
        let id = first.id;
        let (plan, mut bank) = live(vec![first, utility(0.25)]);
        let state = crate::audio::fx_gain::FxGain::new(0.5);
        state.set_rack(Some(super::super::Rack::new(plan, 0)), 48000);
        let mut dsp = state.prepare();
        let mut frames = [[0.; 2]; 1025];
        frames[514] = [-0.75, 0.25];
        dsp.process(&state, &mut frames);
        assert_eq!(frames[514], [-0.375, 0.125]);
        dsp.process(&state, &mut [[0.; 2]; 256]);
        bank.poll(0.);
        let (i, o) = bank.rack.read();
        assert_eq!(i.hold, [0.75, 0.25]);
        assert_eq!(o.hold, [0.375, 0.125]);
        let mid = bank.devices[&id].read().1;
        assert_eq!(mid.hold, [1.5, 0.5]);
        assert!(mid.rms > 0. && mid.rms < mid.max());
        bank.poll(0.);
        assert_eq!(bank.devices[&id].read().1.peak, [0.; 2]);
        assert_eq!(bank.devices[&id].read().1.max(), 1.5);
        bank.reset();
        assert_eq!(bank.devices[&id].read().1.max(), 0.);
        assert_eq!(bank.rack.read().1.max(), 0.);
    }

    #[test]
    fn bypassed_subtrees_are_not_measured_and_parallel_sum_is_visible() {
        let mut bypass = FxNode::new(
            "Off",
            FxKind::SerialChain {
                children: vec![utility(2.)],
            },
        );
        bypass.enabled = false;
        let branches = vec![utility(1.), utility(1.)];
        let parallel = FxNode::new("Sum", FxKind::ParallelChain { branches });
        let sum = parallel.id;
        let (plan, mut bank) = live(vec![bypass, parallel]);
        let mut frames = [[0.625, -0.5]; 513];
        plan.process(&mut frames, 48000);
        bank.poll(0.);
        assert_eq!(bank.devices.len(), 3);
        assert_eq!(bank.devices[&sum].read().1.hold, [1.25, 1.]);
        assert_eq!(bank.rack.read().1.hold, [1.25, 1.]);
        assert_eq!(frames, [[0.625, -0.5]; 513]);
    }

    #[test]
    fn reset_drops_pending_peaks_and_fault_does_not_poison_next_reading() {
        let mut meter = Meter::default();
        meter.probe.capture(&[[f32::NAN, 0.]], 48000);
        meter.poll(0.);
        assert!(meter.readout.max().is_infinite());
        meter.probe.capture(&[[1.3, 1.4]], 48000);
        meter.reset();
        meter.probe.capture(&[[0.2, 0.3]], 48000);
        meter.poll(0.);
        assert_eq!(meter.readout.peak, [0.2, 0.3]);
        assert_eq!(meter.readout.hold, [0.2, 0.3]);
    }
}
