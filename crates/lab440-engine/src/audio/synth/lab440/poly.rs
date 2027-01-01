//! A lane is one note, never a later sample of a recursive filter.
//! Compile the single, series or parallel audio path once per block.
//! Unrecognized wiring stays with the full graph evaluator.
#[cfg(test)]
mod dual_tests;
pub(super) mod stage;
use super::{Expression, LabPatch, LabVoice, routing::bounded};
use crate::devices::lab440::graph::{Input, Node};

#[derive(Default, Clone, Copy)]
pub(in crate::audio::synth) struct QuadPlan {
    modular: bool,
    mix: [f32; 4],
    pitch: [f32; 4],
    lfo: bool,
    solo: bool,
    paired: bool,
    filter: f32,
    sweep: f32,
    series: f32,
    parallel: f32,
    sweep_b: f32,
    vca_b: f32,
    gain: f32,
    vca: f32,
    out: f32,
}

#[derive(Default, Clone, Copy)]
pub(super) struct Lane {
    pub(super) time: f64,
    pub(super) expression: Expression,
    pub(super) repatched: bool,
    pub(super) cv: f32,
    pub(super) res_cv: f64,
}

use super::{
    Oscillator,
    ladder::{Bias, Ladder},
};

// Keep the routing and envelope code common. A short group advances exactly
// two circuits, with no fabricated silent voices and no extra release tails.
pub(super) struct Width;
pub(super) trait Batch<const N: usize> {
    fn bank(v: [&mut Oscillator; N], dt: [f64; N]);
    fn lane(v: [&mut Oscillator; N]) -> [f64; N];
    fn layers(v: [(&mut Oscillator, &mut Oscillator); N]) -> ([f64; N], [f64; N]);
    fn ladder(l: [&mut Ladder; N], x: &mut [[f64; N]; 2], b: [Bias; N], hq: bool);
}
macro_rules! width {
    ($n:literal,$bank:ident,$lane:ident,$layers:ident,$run:ident) => {
        impl Batch<$n> for Width {
            #[inline]
            fn bank(v: [&mut Oscillator; $n], dt: [f64; $n]) {
                Oscillator::$bank(v, dt)
            }
            #[inline]
            fn lane(v: [&mut Oscillator; $n]) -> [f64; $n] {
                Oscillator::$lane(v)
            }
            #[inline]
            fn layers(v: [(&mut Oscillator, &mut Oscillator); $n]) -> ([f64; $n], [f64; $n]) {
                Oscillator::$layers(v)
            }
            #[inline]
            fn ladder(l: [&mut Ladder; $n], x: &mut [[f64; $n]; 2], b: [Bias; $n], hq: bool) {
                super::ladder::quad::$run(l, x, b, hq)
            }
        }
    };
}
width!(4, bank, lane4, layers4, run);
width!(2, bank_two, lane2, layers2, run_two);

impl QuadPlan {
    // A cable layout that cannot use the compiled chain can still batch
    // independent lanes. Keep the original graph and its exact node order.
    pub(in crate::audio::synth) fn for_render(p: &LabPatch) -> Option<Self> {
        Self::new(p).or_else(|| {
            (!p.graph.is_legacy()).then_some(Self {
                modular: true,
                ..Self::default()
            })
        })
    }

    pub(in crate::audio::synth) fn new(p: &LabPatch) -> Option<Self> {
        // A single-rate stock Classic costs less than gathering its state.
        if p.bandpass
            || (p.graph.filter_connected(true) && p.filter_b.bandpass)
            || (p.graph.is_legacy() && !p.ladder && !p.hq)
        {
            return None;
        }
        if p.graph.is_legacy() {
            return (p.filter_connected && p.output_connected).then(|| Self {
                sweep: f32::from(p.envelope_connected),
                ..Self::default()
            });
        }
        let mut q = Self::default();
        let input_a = p.graph.filter_input(false);
        let input_b = p.graph.filter_input(true);
        for w in p.graph.iter() {
            match (w.from, w.to) {
                (Node::Vco1 | Node::Vco2 | Node::Vco3 | Node::Vco4, Input::Mix) => {
                    q.mix[w.from as usize - Node::Vco1 as usize] = w.amount
                }
                (Node::Lfo, Input::Pitch1 | Input::Pitch2 | Input::Pitch3 | Input::Pitch4) => {
                    q.pitch[w.to as usize - Input::Pitch1 as usize] = w.amount
                }
                (Node::Mix, to) if to == input_a => q.filter = w.amount,
                (Node::FilterEnv, Input::Cutoff) => q.sweep = w.amount,
                (Node::Filter, Input::Vca) => q.vca = w.amount,
                (Node::Filter, to) if to == input_b => q.series = w.amount,
                (Node::Mix, to) if to == input_b => q.parallel = w.amount,
                (Node::FilterEnv, Input::CutoffB) => q.sweep_b = w.amount,
                (Node::FilterB, Input::Vca) => q.vca_b = w.amount,
                (Node::Env, Input::Gain) => q.gain = w.amount,
                (Node::Vca, Input::Out) => q.out = w.amount,
                _ => return None,
            }
        }
        q.solo = p.second_level == 0. && p.third.level == 0. && p.fourth.level == 0.;
        // The two-layer path needs two live circuits on all four voices.
        // Route a muted second layer through the ordinary mixer until its
        // fade completes. Additional mixer inputs also use that path.
        q.paired = cfg!(target_arch = "x86_64")
            && q.mix[1] != 0.
            && q.mix[2..] == [0.; 2]
            && p.second_level != 0.;
        q.lfo = (0..4).any(|i| q.pitch[i] != 0. && q.mix[i] != 0.);
        // Recognize topology rather than preset names or fixed cable levels.
        let path = (q.series != 0., q.parallel != 0., q.vca != 0., q.vca_b != 0.);
        match path {
            (false, false, true, false)
            | (true, false, false, true)
            | (false, true, true, true) => {}
            _ => return None,
        }
        (q.mix[0] != 0. && q.filter != 0. && q.gain != 0. && q.out != 0.).then_some(q)
    }

    #[inline]
    fn lfo_sample(&self, v: &mut LabVoice, p: &LabPatch) -> f32 {
        if self.lfo {
            bounded(v.modules.lfo(p, 0.))
        } else {
            0.
        }
    }

    fn mixer(&self, v: &mut LabVoice, p: &LabPatch, bend: f32) -> f32 {
        let lfo = self.lfo_sample(v, p);
        let fm = |i: usize| p.fm_depth * (lfo * self.pitch[i]).clamp(-1., 1.);
        // Zero on the panel does not mean a muted oscillator has
        // finished its fade. Preserve its phase until it actually stops.
        if self.solo && v.levels == [0.; 3] && v.layers.iter().all(|o| o.rate == 0.) {
            let x = bounded(v.vco(0, p, bend, fm(0)) as f32) * self.mix[0];
            return bounded(v.color.mix(f64::from(x), p) as f32);
        }
        let mut x = if self.mix[1] != 0. {
            let [a, b] = v.vco_pair(p, bend, [fm(0), fm(1)]);
            bounded(a as f32) * self.mix[0] + bounded(b as f32) * self.mix[1]
        } else {
            bounded(v.vco(0, p, bend, fm(0)) as f32) * self.mix[0]
        };
        for i in 2..4 {
            if self.mix[i] != 0. {
                x += bounded(v.vco(i, p, bend, fm(i)) as f32) * self.mix[i];
            }
        }
        // Keep the original single-filter ceiling. The dual evaluator
        // bounds oscillator outputs and the mixer output, not the sum.
        let sum = if self.dual() { x } else { bounded(x) };
        bounded(v.color.mix(f64::from(sum), p) as f32)
    }

    #[inline]
    fn b_input(&self, mix: f32, a: f32) -> f64 {
        f64::from(if self.series != 0. {
            a * self.series
        } else {
            mix * self.parallel
        })
    }

    // Each cable terminates at a float jack, including between A and B.
    #[inline]
    fn output(&self, v: &mut LabVoice, p: &LabPatch, a: f32, b: f32, lane: Lane) -> f32 {
        if v.released && v.env < 1e-5 && v.level < 1e-5 {
            v.done = true;
            v.last_sample = 0.;
            v.cable_tail = 0.;
            return 0.;
        }
        let signal = if self.parallel != 0. {
            let [a, b] = v.align.process(p, a, b);
            a * self.vca + b * self.vca_b
        } else if self.series != 0. {
            b * self.vca_b
        } else {
            a * self.vca
        };
        let gain = (bounded(v.env as f32) * self.gain).clamp(0., 1.);
        let y = bounded(bounded(gain * signal) * self.out);
        v.finish(p, f64::from(y), lane.expression, lane.repatched, lane.time)
    }

    // A bass note or the tail of a chord can reuse the compiled wires
    // without running three empty lanes through the nonlinear solvers.
    pub(in crate::audio::synth) fn tick_one(
        &self,
        v: &mut LabVoice,
        p: &LabPatch,
        bend: f32,
        released: bool,
        expr: Expression,
    ) -> f32 {
        if v.finished() {
            return 0.;
        }
        let (bend, time, cv, expression, repatched) = v.begin(p, bend, released, expr);
        let mix = self.mixer(v, p, bend);
        let a = bounded(v.vcf_a.vcf(
            p,
            f64::from(mix * self.filter),
            time,
            cv,
            self.sweep as f64,
            0.,
        ) as f32);
        let b = bounded(
            v.vcf_b
                .vcf(p, self.b_input(mix, a), time, cv, self.sweep_b as f64, 0.) as f32,
        );
        self.output(
            v,
            p,
            a,
            b,
            Lane {
                res_cv: 0.,
                time,
                cv,
                expression,
                repatched,
            },
        )
    }

    pub(in crate::audio::synth) fn dual(&self) -> bool {
        self.vca_b != 0.
    }

    #[inline]
    pub(in crate::audio::synth) fn tick_two(
        &self,
        voices: [&mut LabVoice; 2],
        p: &LabPatch,
        bend: [f32; 2],
        released: [bool; 2],
        expr: [Expression; 2],
    ) -> [f32; 2] {
        self.tick_group(voices, p, bend, released, expr)
    }
    #[inline]
    pub(in crate::audio::synth) fn tick(
        &self,
        voices: [&mut LabVoice; 4],
        p: &LabPatch,
        bend: [f32; 4],
        released: [bool; 4],
        expr: [Expression; 4],
    ) -> [f32; 4] {
        self.tick_group(voices, p, bend, released, expr)
    }
    fn tick_group<const N: usize>(
        &self,
        mut voices: [&mut LabVoice; N],
        p: &LabPatch,
        bend: [f32; N],
        released: [bool; N],
        expr: [Expression; N],
    ) -> [f32; N]
    where
        Width: Batch<N>,
    {
        if self.modular {
            return LabVoice::tick_stack(&mut voices, p, bend, released, expr);
        }
        let mut pitch = [0.; N];
        let mut batch = p.graph.is_legacy() && cfg!(target_arch = "x86_64");
        let mut lanes = [Lane::default(); N];
        let mut mix = [0.; N];
        let mut input = [0.; N];
        let mut gains = [[0.; 2]; N];
        let mut scale = super::oscillator::Fm::default();
        let mut dt = [[0.; N]; 2];
        for i in 0..N {
            let voice = &mut voices[i];
            let (bend, time, cv, expression, repatched) =
                voice.begin(p, bend[i], released[i], expr[i]);
            lanes[i] = Lane {
                res_cv: 0.,
                time,
                cv,
                expression,
                repatched,
            };
            if p.graph.is_legacy() {
                if voice.released && voice.env < 1e-5 && voice.level < 1e-5 {
                    voice.done = true;
                    batch = false;
                }
                pitch[i] = bend;
            } else if self.paired {
                let lfo = self.lfo_sample(voice, p);
                let fm = |i: usize| p.fm_depth * (lfo * self.pitch[i]).clamp(-1., 1.);
                gains[i] = [voice.prepare_vco(0, p, bend), voice.prepare_vco(1, p, bend)];
                dt[0][i] =
                    voice
                        .primary
                        .prepare_frame(fm(0), p.saw, voice.color.pitch[0], &mut scale);
                dt[1][i] =
                    voice.layers[0].prepare_frame(fm(1), p.saw, voice.color.pitch[1], &mut scale);
            } else {
                mix[i] = self.mixer(voice, p, bend);
                input[i] = f64::from(mix[i] * self.filter);
            }
        }
        if p.graph.is_legacy() {
            if batch {
                #[cfg(target_arch = "x86_64")]
                {
                    let mut start = 0;
                    if p.second_level > 0. {
                        let mut levels = [[0.; N]; 2];
                        for j in 0..2 {
                            levels[j] =
                                std::array::from_fn(|i| voices[i].prepare_vco(j, p, pitch[i]));
                            let ratio = voices.each_ref().map(|v| v.color.pitch[j]);
                            let mut oscs = voices.each_mut().map(|v| {
                                if j == 0 {
                                    &mut v.primary
                                } else {
                                    &mut v.layers[0]
                                }
                            });
                            let d = std::array::from_fn(|i| {
                                oscs[i].prepare_frame(0., p.saw, ratio[i], &mut scale)
                            });
                            <Width as Batch<N>>::bank(oscs, d);
                        }
                        let (a, b) = <Width as Batch<N>>::layers(
                            voices
                                .each_mut()
                                .map(|v| (&mut v.primary, &mut v.layers[0])),
                        );
                        for i in 0..N {
                            input[i] += a[i] * levels[0][i];
                            input[i] += b[i] * levels[1][i];
                        }
                        start = 2;
                    }
                    for layer in start..4 {
                        let gains: [f64; N] =
                            std::array::from_fn(|i| voices[i].prepare_vco(layer, p, pitch[i]));
                        let ratio = voices.each_ref().map(|v| v.color.pitch[layer]);
                        let mut oscs = voices.each_mut().map(|v| {
                            if layer == 0 {
                                &mut v.primary
                            } else {
                                &mut v.layers[layer - 1]
                            }
                        });
                        if oscs.iter().all(|o| o.rate == 0.) {
                            continue;
                        }
                        if oscs.iter().any(|o| o.rate == 0.) {
                            for i in 0..N {
                                if oscs[i].rate != 0. {
                                    input[i] += oscs[i].oscillator(0., p.saw, ratio[i]) * gains[i];
                                }
                            }
                            continue;
                        }
                        let d = std::array::from_fn(|i| {
                            oscs[i].prepare_frame(0., p.saw, ratio[i], &mut scale)
                        });
                        <Width as Batch<N>>::bank(oscs.each_mut().map(|v| &mut **v), d);
                        let y = <Width as Batch<N>>::lane(oscs);
                        for i in 0..N {
                            input[i] += y[i] * gains[i];
                        }
                    }
                }
            }
            for i in 0..N {
                let v = &mut voices[i];
                if v.done {
                    continue;
                }
                if !batch {
                    for j in 0..4 {
                        input[i] += v.vco(j, p, pitch[i], 0.);
                    }
                }
                input[i] = v.color.mix(input[i], p);
            }
        }
        if self.paired {
            <Width as Batch<N>>::bank(voices.each_mut().map(|v| &mut v.primary), dt[0]);
            <Width as Batch<N>>::bank(voices.each_mut().map(|v| &mut v.layers[0]), dt[1]);
            let (a, b) = <Width as Batch<N>>::layers(
                voices
                    .each_mut()
                    .map(|v| (&mut v.primary, &mut v.layers[0])),
            );
            for i in 0..N {
                let sum = bounded((a[i] * gains[i][0]) as f32) * self.mix[0]
                    + bounded((b[i] * gains[i][1]) as f32) * self.mix[1];
                mix[i] = if self.dual() { sum } else { bounded(sum) };
            }
            let colors = voices.each_mut().map(|v| &mut v.color);
            mix = super::character::Character::mix_group(colors, mix, p).map(bounded);
            input = mix.map(|v| f64::from(v * self.filter));
        }
        let a = stage::run::<false, N>(&mut voices, p, &lanes, input, self.sweep);
        if p.graph.is_legacy() {
            return std::array::from_fn(|i| {
                let v = &mut voices[i];
                if v.done {
                    return 0.;
                }
                let l = lanes[i];
                v.finish(p, a[i] * v.env, l.expression, l.repatched, l.time)
            });
        }
        let a = a.map(|x| bounded(x as f32));
        let b = if self.dual() {
            let inputs = std::array::from_fn(|i| self.b_input(mix[i], a[i]));
            stage::run::<true, N>(&mut voices, p, &lanes, inputs, self.sweep_b)
                .map(|x| bounded(x as f32))
        } else {
            [0.; N]
        };
        std::array::from_fn(|i| self.output(voices[i], p, a[i], b[i], lanes[i]))
    }
}
