//! Passive live meters. Only the audio plan writes peaks and energy. One UI reader
//! drains peaks for both the docked and detached views, retaining brief overloads.
mod short_term;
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
    loud: short_term::ShortTerm,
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
        self.loud.capture(frames, rate, energy.is_finite());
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
    pub lufs: Option<f32>,
    pub window_peak: f32,
}
impl Level {
    pub fn change(self, out: Self, lufs: bool) -> Option<f32> {
        if !self.max().is_finite() || !out.max().is_finite() {
            return None;
        }
        if lufs {
            let (a, b) = (self.lufs?, out.lufs?);
            return (a.is_finite() && a >= -80. && !b.is_nan() && b != f32::INFINITY)
                .then_some(b - a);
        }
        (self.rms >= 0.0001 && self.rms.is_finite() && out.rms.is_finite())
            .then(|| 20. * (out.rms / self.rms).log10())
    }
    pub fn max(&self) -> f32 {
        self.hold[0].max(self.hold[1])
    }
}

#[derive(Default)]
struct Meter {
    probe: Arc<Probe>,
    readout: Level,
    active: bool,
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
        self.active = active;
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
    trim: Arc<AtomicU32>,
    changed: Option<std::time::Instant>,
    signal: Option<std::time::Instant>,
    last_tick: u32,
    last_audio: Option<std::time::Instant>,
}
impl Stage {
    fn enable_lufs(&self, active: bool) {
        self.input.probe.loud.enable(active);
        self.output.probe.loud.enable(active);
    }
    fn renew(&mut self) {
        for meter in [&mut self.input, &mut self.output] {
            meter.probe.loud.invalidate();
            meter.readout.lufs = None;
            meter.readout.window_peak = 0.;
        }
    }
    pub(super) fn wrap(&self, processor: Plan) -> Plan {
        Plan::Serial(vec![
            Plan::Level(self.input.probe.clone()),
            processor,
            Plan::Level(self.output.probe.clone()),
        ])
    }
    pub(super) fn wrap_device(&self, id: FxId, processor: Plan) -> Plan {
        Plan::Serial(vec![
            Plan::Level(self.input.probe.clone()),
            processor,
            Plan::OutputTrim(id, self.trim.clone()),
            Plan::Level(self.output.probe.clone()),
        ])
    }
    // A second click during the ramp must not compensate the same reading twice.
    pub fn can_match(&self) -> bool {
        self.signal.is_some_and(|t| t.elapsed().as_millis() < 150)
            && self
                .changed
                .is_none_or(|at| at.elapsed().as_millis() >= 650)
    }
    pub fn set_trim(&mut self, linear: f32) {
        self.trim.store(linear.to_bits(), Relaxed);
        self.changed = Some(std::time::Instant::now());
        self.renew();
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
        let tick = self.output.probe.loud.ticks();
        if tick != self.last_tick {
            self.last_tick = tick;
            self.last_audio = Some(std::time::Instant::now());
        } else if self
            .last_audio
            .is_some_and(|t| t.elapsed().as_millis() > 250)
        {
            self.last_audio = None;
            self.renew();
        }
        for meter in [&mut self.input, &mut self.output] {
            let value = meter.probe.loud.read();
            meter.readout.lufs = value.map(|v| v.0);
            meter.readout.window_peak = value.map_or(0., |v| v.1);
        }
        // Large host buffers can span several UI polls. Keep a short grace
        // period for empty polls, but reject a closed gate or an isolated tail.
        if self.input.active || self.output.active {
            self.signal = (self.input.active && self.output.active).then(std::time::Instant::now);
        }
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
                bank.devices.insert(
                    node.id,
                    Stage {
                        trim: Arc::new(AtomicU32::new(node.output_gain().to_bits())),
                        ..Stage::default()
                    },
                );
                if let Some(children) = node.children() {
                    collect(bank, children);
                }
            }
        }
        let mut bank = Bank::default();
        collect(&mut bank, chain.nodes());
        bank
    }
    pub fn enable_lufs(&self, active: bool) {
        self.rack.enable_lufs(active);
        for stage in self.devices.values() {
            stage.enable_lufs(active);
        }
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

#[cfg(test)]
mod trim_tests {
    use super::*;
    use crate::audio::effects::{CrossoverHistory, Rack, Routing, compile, compile_live};
    use elevate::musical::fx::{FxEdit, FxKind, wiring::Wiring};
    use elevate::musical::track::TrackDevice;
    #[test]
    fn output_trim_live_ramps_without_repatching_and_matches_export_and_bypass() {
        let mut n = FxNode::new(
            "Utility",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.utility".into(),
                },
                parameters: [(0, 0.5)].into(),
            },
        );
        let id = n.id;
        n.output_db10 = 60;
        let mut chain = FxChain::restore(vec![n]).unwrap();
        let scalar = elevate::devices::fx_gain::compile(&chain).unwrap();
        assert!((scalar - 1.).abs() < 0.003);
        chain
            .apply(FxEdit::Wiring(Some(Wiring::serial(&[(2, 2)]))))
            .unwrap();
        let offline = |chain: &FxChain| {
            let mut data = [[0.5, -0.25]; 512];
            compile(
                chain,
                &Default::default(),
                &Default::default(),
                &Default::default(),
                48000,
            )
            .unwrap()
            .process(&mut data, 48000);
            data
        };
        let expected = offline(&chain);
        assert_eq!(expected[0], [0.5 * scalar, -0.25 * scalar]);
        chain.apply(FxEdit::OutputTrim(id, 0)).unwrap();
        let (plan, mut bank) = compile_live(
            &chain,
            &Default::default(),
            &Default::default(),
            &Default::default(),
            48000,
        )
        .unwrap();
        let route = Routing::new();
        route.set(Some(Rack::new(plan, 48000)), 48000);
        let mut history = CrossoverHistory::new();
        let mut render = || {
            let mut data = [[0.5, -0.25]; 512];
            route.process_timed(&mut data, None, &mut history);
            data
        };
        assert_eq!(render()[0], [0.25, -0.125]);
        bank.poll(0.);
        let stage = bank.devices.get_mut(&id).unwrap();
        assert!(stage.can_match());
        stage.set_trim(scalar * 2.);
        assert!(!stage.can_match());
        let ramp = render();
        assert!(ramp[0][0] > 0.25 && ramp[0][0] < 0.255);
        assert_eq!(ramp[511], expected[511]);
        assert_eq!(render(), expected);
        stage.set_trim(1.);
        assert_eq!(render()[511], [0.25, -0.125]);
        chain.apply(FxEdit::OutputTrim(id, 60)).unwrap();
        chain.apply(FxEdit::Toggle(id)).unwrap();
        assert_eq!(offline(&chain)[0], [0.5, -0.25]);
    }
}
