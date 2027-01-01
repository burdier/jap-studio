//! Lab 440 performance layer. Each MIDI note owns its circuit copies and
//! expression. Channel zero is the lower-zone manager. MIDI pitch sensitivity
//! defaults to two semitones there, or the patch's range on member channels.
use super::{
    EnvStage, LabPatch, NativeSynthEngine, SynthEngineKind, Voice,
    lab440::{Expression, LabVoice},
    soft_limit,
};
use crate::devices::{lab440 as lab, synth::SynthParams};
mod bend;
mod glide;
mod groups;
use groups::Render;
pub(super) use groups::overlap::Helper;
use std::sync::atomic::{AtomicUsize, Ordering};

// Bound each kind of worker independently. A scheduled track can prepare
// its next block even when its voice layout cannot use the SIMD pair pool.
pub struct WorkerSlot(&'static AtomicUsize);
impl WorkerSlot {
    pub fn claim(counter: &'static AtomicUsize) -> Option<Self> {
        let slot = Self(counter);
        let previous = counter.fetch_add(1, Ordering::Relaxed);
        (previous < 4).then_some(slot)
    }
}
impl Drop for WorkerSlot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Copy)]
pub(super) struct Member {
    pub(super) cents: f32,
    pub(super) slide: f32,
    pub(super) pressure: f32,
    pedal: bool,
    rpn: [u8; 2],
    bend: f32,
    range_cents: Option<u16>,
}
impl Default for Member {
    fn default() -> Self {
        Self {
            cents: 0.,
            slide: 0.,
            pressure: 0.,
            pedal: false,
            rpn: [127, 127],
            bend: 0.,
            range_cents: None,
        }
    }
}

// Graph decoding and cable sorting are invariant across blocks until a
// Lab control changes. Compare the complete bit pattern, including -0.
pub(super) struct Prepared {
    key: [u32; lab::COUNT],
    pub(super) patch: LabPatch,
    connected: bool,
    probe: bool,
    plan: Option<super::lab440::QuadPlan>,
}
impl Prepared {
    pub(super) fn get<'a>(cache: &'a mut Option<Self>, params: &SynthParams) -> &'a Self {
        let key = params.lab.map(f32::to_bits);
        if cache.as_ref().is_some_and(|p| p.key != key) {
            *cache = None;
        }
        cache.get_or_insert_with(|| Self::new(key, params))
    }

    fn new(key: [u32; lab::COUNT], params: &SynthParams) -> Self {
        let patch = LabPatch::from_params(params);
        let connected = if patch.graph.is_legacy() {
            patch.output_connected
        } else {
            patch.graph.audible()
        };
        let probe = connected
            && !patch.graph.is_legacy()
            && patch.graph.iter().any(|w| w.from == lab::graph::Node::Lfo);
        let plan = super::lab440::QuadPlan::for_render(&patch);
        Self {
            key,
            patch,
            connected,
            probe,
            plan,
        }
    }
}
const COPIES: usize = 4;
pub(super) struct Stack {
    // Allocated at engine preparation, never on note-on or in render.
    units: Box<[LabVoice]>,
    levels: [f32; COPIES],
    pan: [f32; COPIES],
}
fn position(i: usize, n: usize) -> f32 {
    if n <= 1 {
        0.
    } else {
        2. * i as f32 / (n - 1) as f32 - 1.
    }
}
// With equal-power panning, channel power is proportional to 1 ± pan.
// Separate pitch order from spatial order so both channels have the same
// pitch centroid. Keep the existing detunes and set of stereo positions.
#[inline]
fn stereo_position(i: usize, n: usize) -> f32 {
    if n == COPIES {
        [-1. / 3., 1., -1., 1. / 3.][i]
    } else {
        position(i, n)
    }
}

impl Stack {
    pub(super) fn new() -> Self {
        Self {
            units: vec![LabVoice::default(); COPIES].into_boxed_slice(),
            levels: [0.; COPIES],
            pan: [0.; COPIES],
        }
    }
    pub(super) fn start(&mut self, note: u8, sr: f32, p: &LabPatch, age: u64) {
        self.levels.fill(0.);
        let n = p.unison.clamp(1, COPIES);
        for i in 0..n {
            self.units[i].strike(
                note,
                sr,
                p,
                (age as u32).wrapping_mul(4).wrapping_add(i as u32),
            );
            self.levels[i] = 1.;
            self.pan[i] = stereo_position(i, n) * p.spread;
        }
    }
    fn tick(
        &mut self,
        p: &LabPatch,
        (expression, bend, released): (Expression, f32, bool),
        pan: f32,
        slew: f32,
        dual: Option<&super::lab440::QuadPlan>,
    ) -> (f32, f32) {
        let tick = |unit: &mut LabVoice, pitch| match dual {
            Some(q) => q.tick_one(unit, p, pitch, released, expression),
            None => unit.tick_mod(p, pitch, released, expression),
        };
        let n = p.unison.clamp(1, COPIES);
        if n == 1 && self.levels == [1., 0., 0., 0.] && self.pan[0] == 0. {
            let sample = tick(&mut self.units[0], bend);
            if pan == 0. {
                return (sample, sample);
            }
            return (
                sample * (1. - pan).max(0.).sqrt(),
                sample * (1. + pan).max(0.).sqrt(),
            );
        }
        let (mut l, mut r, mut sum) = (0., 0., 0.);
        for i in 0..COPIES {
            let gain = &mut self.levels[i];
            if i >= n {
                *gain = (*gain - slew).max(0.);
                if *gain == 0. {
                    continue;
                }
            } else if *gain == 0. {
                // Join a held note at its current capacitor voltages and envelope.
                self.units.copy_within(0..1, i);
                self.pan[i] = stereo_position(i, n) * p.spread;
            }
            if i < n {
                *gain = (*gain + slew).min(1.);
            }
            let pos = position(i.min(n - 1), n);
            self.pan[i] += (stereo_position(i.min(n - 1), n) * p.spread - self.pan[i]) * slew;
            let balance = pan + self.pan[i] * (1. - pan.abs());
            let sample = tick(&mut self.units[i], bend + pos * p.detune * 0.01) * *gain;
            l += sample * (1. - balance).max(0.).sqrt();
            r += sample * (1. + balance).max(0.).sqrt();
            sum += *gain;
        }
        (l / sum.max(1.), r / sum.max(1.))
    }
}

impl NativeSynthEngine {
    pub(super) fn reset_members(&mut self) {
        self.members.fill(Member::default());
        if self.params.engine == SynthEngineKind::Lab440 {
            self.pitch_bend_ratio = 1.;
            self.mod_wheel = 0.;
        }
    }

    pub(super) fn release_lab(&mut self, matches: impl Fn(&Voice) -> bool) {
        for v in &mut self.voices {
            if v.active && matches(v) && !matches!(v.stage, EnvStage::StealFade | EnvStage::Release)
            {
                v.deferred = self.members[0].pedal || self.members[v.channel as usize].pedal;
                if !v.deferred {
                    v.stage = EnvStage::Release;
                }
            }
        }
    }

    pub(super) fn lab_midi(&mut self, status: u8, a: u8, b: u8) -> bool {
        let channel = if self.params.get_param(lab::MPE) >= 0.5 {
            status & 15
        } else {
            0
        };
        let state = &mut self.members[channel as usize];
        let kind = status & 0xf0;
        match (kind, a) {
            (0x90, _) if b > 0 => self.trigger_note(a, b, 0., channel, None),
            (0x80 | 0x90, _) => {
                self.release_lab(|v| v.note == a && v.channel == channel && v.note_id.is_none())
            }
            (0xb0, 101) => state.rpn[0] = b,
            (0xb0, 100) => state.rpn[1] = b,
            (0xb0, 6 | 38) if state.rpn == [0, 0] => {
                self.set_bend_sensitivity(channel, a, b);
            }
            (0xb0, 64) => {
                state.pedal = b >= 64;
                if !state.pedal {
                    self.release_lab(|v| v.deferred);
                }
            }
            (0xb0, 120 | 123) => {
                if channel == 0 {
                    if a == 120 {
                        self.panic();
                    } else {
                        self.all_off();
                    }
                } else {
                    *state = Member::default();
                    for v in &mut self.voices {
                        if v.channel == channel && v.active {
                            v.stage = EnvStage::Release;
                            if a == 120 {
                                v.active = false;
                            }
                        }
                    }
                }
            }
            (0xb0, 121) => {
                *state = Member::default();
                if channel == 0 {
                    self.pitch_bend_ratio = 1.;
                    self.mod_wheel = 0.;
                }
                for v in &mut self.voices {
                    if v.channel == channel && v.note_id.is_none() {
                        v.mpe_cents = 0.;
                        v.mpe_pressure = 0.;
                        v.mpe_slide = 0.;
                    }
                }
                self.release_lab(|v| v.deferred);
            }
            (0xe0, _) => {
                state.bend = (i32::from(b) * 128 + i32::from(a) - 8192) as f32 / 8192.;
                self.apply_lab_bend(channel);
            }
            (0xd0, _) | (0xa0, _) | (0xb0, 74) => {
                let pressure = f32::from(if kind == 0xd0 { a } else { b }) / 127.;
                let slide = ((f32::from(b) - 64.) / 63.).clamp(-1., 1.);
                if kind == 0xd0 {
                    state.pressure = pressure;
                }
                if kind == 0xb0 {
                    state.slide = slide;
                }
                for v in &mut self.voices {
                    if !v.is_member(channel) {
                        continue;
                    }
                    match kind {
                        0xb0 => v.mpe_slide = slide,
                        0xd0 => v.mpe_pressure = pressure,
                        _ if v.note == a => v.mpe_pressure = pressure,
                        _ => {}
                    }
                }
            }
            _ => return false,
        }
        true
    }

    pub(super) fn render_lab440(&mut self, left: &mut [f32], right: &mut [f32]) {
        let prepared = Prepared::get(&mut self.lab_cache, &self.params);
        let patch = &prepared.patch;
        if self.params.glide > 0.02 && !left.is_empty() && !right.is_empty() {
            glide::prepare(&mut self.voices, patch, self.params.glide, self.sample_rate);
        }
        let connected = prepared.connected;
        let wet = self.returns.configure(&patch.fx, self.bpm, connected);
        if !connected {
            self.ensemble.reset();
        }
        let probe = if prepared.probe {
            self.voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.active)
                .max_by_key(|(_, v)| (v.stage != EnvStage::Release, v.age))
                .map(|(i, v)| (i, v.age))
        } else {
            None
        };
        if let Some((_, age)) = probe {
            let timing = lab::lfo::Timing::new(patch.lfo_trim, (age as u32).wrapping_mul(4));
            self.probe.begin(age, timing.hz(patch.lfo_rate));
        } else {
            self.probe.reset();
        }
        let bend = 12. * self.pitch_bend_ratio.log2();
        let gain = self.params.gain * self.master_volume * 0.36;
        let slew = 1. / (0.004 * self.sample_rate as f32);
        let fade = 1. / (0.006 * self.sample_rate as f32);
        let mut render = Render::new(
            patch,
            prepared.plan,
            &self.voices,
            self.members[0],
            bend,
            self.mod_wheel,
            slew,
            fade,
            self.params.touch,
        );
        let split = self.overlap.as_mut().is_some_and(|helper| {
            helper.render(
                &mut render,
                &mut self.voices,
                left,
                right,
                probe.map(|(i, _)| i),
                &mut self.probe,
            )
        });
        for (l, r) in left.iter_mut().zip(right) {
            let (a, b) = if split {
                (*l, *r)
            } else {
                let xy = render.sample(&mut self.voices);
                if let Some((i, _)) = probe {
                    let v = &self.voices[i];
                    if v.active
                        && let Some(pair) = v.circuit.units[0].probe_lfo()
                    {
                        self.probe.push(pair);
                    }
                }
                xy
            };
            self.gain_smooth += slew * (gain - self.gain_smooth);
            let (a, b) = if connected {
                self.ensemble.process(a, b, patch.ensemble, patch.speed)
            } else {
                (a, b)
            };
            let dry = [a * self.gain_smooth, b * self.gain_smooth];
            let [a, b] = if wet {
                self.returns.process(dry, &patch.fx)
            } else {
                dry
            };
            [*l, *r] = output_pair(a, b);
        }
        if let Some((i, _)) = probe {
            let v = &self.voices[i];
            if v.active && v.circuit.units[0].probe_lfo().is_some() {
                self.probe.publish();
            } else {
                self.probe.reset();
            }
        }
    }
}

// Calibrate after the returns so saved patches keep their gain automation,
// FX drive and feedback. Link the channels to keep the stereo image stable
// when a loud chord reaches the soft knee.
#[inline]
fn output_pair(left: f32, right: f32) -> [f32; 2] {
    const OUTPUT_GAIN: f32 = 1.584_893_2; // +4 dB
    let peak = left.abs().max(right.abs()) * OUTPUT_GAIN;
    let trim = if peak > 0.80 {
        OUTPUT_GAIN * (soft_limit(peak) / peak)
    } else {
        OUTPUT_GAIN
    };
    [left * trim, right * trim]
}

impl Voice {
    // A recycled member channel must not retune the previous release tail.
    fn is_member(&self, channel: u8) -> bool {
        self.active
            && self.channel == channel
            && self.note_id.is_none()
            && !self.deferred
            && !matches!(self.stage, EnvStage::StealFade | EnvStage::Release)
    }
}

#[cfg(test)]
mod tests {
    use super::super::NoteAction;
    use super::*;
    fn engine() -> NativeSynthEngine {
        let mut p = lab::preset(0);
        p.set_param(lab::MPE, 1.);
        p.set_param(lab::BEND_RANGE, 47. / 95.);
        NativeSynthEngine::new(p, 48000)
    }
    fn member(s: &NativeSynthEngine, ch: u8) -> &Voice {
        s.voices
            .iter()
            .find(|v| v.active && v.channel == ch)
            .unwrap()
    }
    #[test]
    fn lab440_output_keeps_stereo_balance_through_overloads() {
        assert_eq!(output_pair(0., 0.), [0., 0.]);
        let mut last = 0.;
        for i in 1..=400 {
            let x = i as f32 * 0.01;
            let [l, r] = output_pair(-0.25 * x, x);
            assert_eq!(l, -0.25 * r);
            assert!(r >= last - 1e-6 && r <= 0.960_001);
            if x <= 0.5 {
                assert!((20. * (r / x).log10() - 4.).abs() < 0.001);
            }
            last = r;
        }
    }

    #[test]
    fn lab440_touch_gives_medium_notes_body_and_keeps_dynamic_range() {
        let rms = |velocity, touch| {
            let mut patch = lab::preset(lab::MEDIANOCHE);
            patch.gain = 0.70;
            patch.touch = touch;
            let mut synth = NativeSynthEngine::new(patch, 48_000);
            synth.midi(0x90, 60, velocity);
            let mut energy = 0.;
            for _ in 0..50 {
                let (mut l, mut r) = ([0.; 240], [0.; 240]);
                synth.render(&mut l, &mut r);
                energy += l.into_iter().chain(r).map(|x| x * x).sum::<f32>();
            }
            (energy / 24_000_f32).sqrt()
        };
        let medium = rms(64, 1.);
        let hard = rms(127, 1.);
        assert!(rms(24, 1.) < medium * 0.55);
        assert!((0.56..0.66).contains(&(medium / rms(64, 0.))));
        assert!(hard > medium * 1.4);
        assert_eq!(hard, rms(127, 0.));
    }

    #[test]
    fn lab440_members_keep_equal_notes_bend_pressure_and_pedal_independent() {
        let mut s = engine();
        for [cmd, a, b] in [
            [0xe1, 0, 96],
            [0x91, 60, 110],
            [0x92, 60, 95],
            [0xd1, 96, 0],
            [0xb2, 74, 127],
            [0xa2, 61, 127],
        ] {
            s.midi(cmd, a, b);
        }
        assert_eq!(member(&s, 1).mpe_cents, 2400.);
        assert_eq!(member(&s, 2).mpe_cents, 0.);
        assert_eq!(member(&s, 1).mpe_pressure, 96. / 127.);
        assert_eq!(member(&s, 2).mpe_pressure, 0.);
        assert_eq!(member(&s, 1).mpe_slide, 0.);
        assert_eq!(member(&s, 2).mpe_slide, 1.);
        s.midi(0xa2, 60, 94);
        assert_eq!(member(&s, 2).mpe_pressure, 94. / 127.);
        s.midi(0xb0, 64, 127);
        s.midi(0x81, 60, 0);
        assert!(member(&s, 1).deferred);
        assert!(!member(&s, 2).deferred);
        s.midi(0xe1, 0, 64);
        assert_eq!(member(&s, 1).mpe_cents, 2400.);
        s.midi(0xb0, 64, 0);
        assert!(member(&s, 1).stage == EnvStage::Release);
        assert!(member(&s, 2).is_member(2));
        s.midi(0xb2, 121, 0);
        assert_eq!(member(&s, 2).mpe_slide, 0.);
        assert_eq!(member(&s, 2).mpe_pressure, 0.);
        s.midi(0xb0, 120, 0);
        assert!(s.voices.iter().all(|v| !v.active));
    }
    #[test]
    fn lab440_scheduled_identical_keys_dont_steal_live_or_sibling_notes() {
        let mut s = engine();
        s.midi(0x90, 60, 99);
        let on = |cents| NoteAction::On {
            velocity: 100,
            pan: 0,
            slide: 1,
            pressure: 127,
            cents: Some(cents),
        };
        s.scheduled_mpe((None, 1), 60, on(-200));
        s.scheduled_mpe((None, 2), 60, on(100));
        s.scheduled_mpe((None, 2), 60, NoteAction::Off);
        let first = s
            .voices
            .iter()
            .find(|v| v.note_id == Some((None, 1)))
            .unwrap();
        assert_eq!(
            (first.mpe_slide, first.mpe_pressure, first.mpe_cents),
            (-1., 1., -200.)
        );
        assert!(!matches!(
            first.stage,
            EnvStage::Release | EnvStage::StealFade
        ));
        assert!(
            s.voices
                .iter()
                .any(|v| v.note_id == Some((None, 2)) && v.stage == EnvStage::Release)
        );
        assert!(s.voices.iter().any(|v| v.is_member(0)));
    }
    #[test]
    fn lab440_touch_and_slide_change_only_the_target_channel_in_rendered_audio() {
        let render = |status: u8| {
            let mut s = engine();
            s.control_param(lab::PRESSURE_DEPTH, 1.);
            s.control_param(lab::SLIDE_DEPTH, 1.);
            s.control_param(lab::CUTOFF, 0.48);
            s.midi(0x91, 69, 95);
            if status != 0 {
                s.midi(status, if status & 0xf0 == 0xd0 { 110 } else { 74 }, 127);
            }
            let (mut l, mut r) = (vec![0.; 4096], vec![0.; 4096]);
            s.render(&mut l, &mut r);
            l
        };
        let plain = render(0);
        assert_eq!(plain, render(0xd2));
        assert_eq!(plain, render(0xb2));
        let power = |v: &[f32]| v[2048..].iter().map(|x| x * x).sum::<f32>();
        assert!(power(&render(0xd1)) > power(&plain) * 1.1);
        assert!(
            plain
                .iter()
                .zip(render(0xb1))
                .any(|(x, y)| (x - y).abs() > 0.001)
        );
    }

    #[test]
    fn lab440_stereo_unison_retains_polyphony_and_tracks_live_changes() {
        let mut s = engine();
        let (mut left, mut right) = ([0.; 2048], [0.; 2048]);
        s.note_on(69, 110, 0.);
        s.render(&mut left, &mut right);
        assert_eq!(left, right);
        for id in [lab::UNISON, lab::DETUNE, lab::SPREAD] {
            s.control_param_normalized(id, 1.);
        }
        s.render(&mut left, &mut right);
        assert!(left.iter().zip(&right).any(|(x, y)| (x - y).abs() > 0.001));
        assert!(
            left.iter()
                .chain(&right)
                .all(|x| x.is_finite() && x.abs() <= 1.)
        );
        for key in 48..59 {
            s.note_on(key, 110, 0.);
        }
        assert_eq!(s.voices.iter().filter(|v| v.active).count(), 12);
        s.control_param(lab::UNISON, 0.);
        s.render(&mut left, &mut right);
        assert!(s.voices.iter().all(|v| v.circuit.levels[1..] == [0.; 3]));
    }
    #[test]
    fn brisa_prepared_controls_follow_automation_and_repatches_in_one_block() {
        let mut a = NativeSynthEngine::new(lab::preset(49), 48000);
        let mut b = NativeSynthEngine::new(lab::preset(49), 48000);
        let graph = LabPatch::from_params(a.params()).graph;
        for e in [&mut a, &mut b] {
            e.note_on(33, 100, 0.);
        }
        for block in 0..180 {
            b.lab_cache = None;
            for e in [&mut a, &mut b] {
                match block {
                    1 => lab::matrix::store_graph(&mut e.params.lab, graph.series().unwrap()),
                    7 => e.control_param_normalized(lab::B_CUTOFF, 0.31),
                    13 => e.control_param_normalized(lab::SECOND_LEVEL, 0.8),
                    30 => e.control_param_normalized(lab::SECOND_LEVEL, 0.5),
                    40 => {
                        e.control_param_normalized(lab::UNISON, 1.);
                        e.note_on(45, 100, 0.);
                    }
                    52 => lab::matrix::store_graph(&mut e.params.lab, graph.parallel().unwrap()),
                    75 => e.control_param_normalized(lab::B_HQ, 0.),
                    112 => e.control_param_normalized(lab::TUNE, 0.48),
                    120 => e.note_off(33),
                    121 => e.note_off(45),
                    152 => e.control_param_normalized(lab::SECOND_LEVEL, 0.62),
                    _ => {}
                }
            }
            let (mut l, mut r, mut x, mut y) = ([0.; 97], [0.; 97], [0.; 97], [0.; 97]);
            a.render(&mut l, &mut r);
            b.render(&mut x, &mut y);
            assert_eq!(
                a.lab_cache.as_ref().unwrap().patch,
                LabPatch::from_params(a.params())
            );
            assert_eq!(l.map(f32::to_bits), x.map(f32::to_bits), "block {block}");
            assert_eq!(r.map(f32::to_bits), y.map(f32::to_bits), "block {block}");
        }
    }
}

impl Stack {
    pub(super) fn copy_from(&mut self, src: &Self) {
        self.levels = src.levels;
        self.pan = src.pan;
        for i in 0..COPIES {
            if src.levels[i] != 0. {
                self.units[i] = src.units[i];
            }
        }
    }
}
