//! Two or four circuits share a wiring order, never oscillator or filter state.
//! Follow the actual cables even when filters precede the mixer, CV is patched,
//! or the dry and driven paths meet at the VCA.
use super::super::{
    oscillator::Fm,
    poly::{Batch, Lane, Width, stage},
};
use super::*;

impl LabVoice {
    pub(in crate::audio::synth::lab440) fn tick_stack<const N: usize>(
        units: &mut [&mut Self; N],
        p: &LabPatch,
        pitch: [f32; N],
        released: [bool; N],
        expr: [Expression; N],
    ) -> [f32; N]
    where
        Width: Batch<N>,
    {
        let mut changed = [false; N];
        let signals: [Signal; N] = std::array::from_fn(|i| {
            let (bend, t, cutoff, e, repatch) = units[i].begin(p, pitch[i], released[i], expr[i]);
            changed[i] = repatch;
            Signal { bend, e, cutoff, t }
        });
        let plan = units[0].routing;
        if !plan.audible {
            for v in units {
                v.done = v.released;
                v.last_sample = 0.;
                v.cable_tail = 0.;
            }
            return [0.; N];
        }
        let mut values = [[0.; Node::ALL.len()]; N];
        for &node in &p.graph.order {
            if plan.active & bit(node) == 0 {
                continue;
            }
            match node {
                Node::Vco1 if plan.paired_vcos && p.second_level != 0. => {
                    Self::pair_stack(units, p, &signals, &mut values);
                }
                Node::Vco2 if plan.paired_vcos => continue,
                Node::Filter if !p.bandpass => {
                    Self::filter_stack::<false, N>(units, p, &signals, &mut values)
                }
                Node::FilterB if !p.filter_b.bandpass => {
                    Self::filter_stack::<true, N>(units, p, &signals, &mut values)
                }
                _ => {
                    for i in 0..N {
                        units[i].route_node(p, node, &mut values[i], signals[i]);
                    }
                }
            }
        }
        std::array::from_fn(|i| {
            let v = &mut units[i];
            let x = v.route_tail(p, &values[i]);
            if v.done {
                v.last_sample = 0.;
                v.cable_tail = 0.;
                return 0.;
            }
            v.finish(p, x, signals[i].e, changed[i], signals[i].t)
        })
    }

    fn filter_stack<const SECOND: bool, const N: usize>(
        units: &mut [&mut Self; N],
        p: &LabPatch,
        signals: &[Signal; N],
        values: &mut [Values; N],
    ) where
        Width: Batch<N>,
    {
        let depth = units[0].routing.sweep[SECOND as usize];
        let mut input = [0.; N];
        let lanes = std::array::from_fn(|i| {
            let (x, cv, res_cv) =
                filter_inputs(&p.graph, &values[i], SECOND, signals[i].cutoff, depth);
            input[i] = x;
            Lane {
                time: signals[i].t,
                cv,
                res_cv,
                ..Lane::default()
            }
        });
        let y = stage::run::<SECOND, N>(units, p, &lanes, input, depth);
        let node = if SECOND { Node::FilterB } else { Node::Filter };
        for i in 0..N {
            values[i][node as usize] = bounded(y[i] as f32);
        }
    }

    fn pair_stack<const N: usize>(
        units: &mut [&mut Self; N],
        p: &LabPatch,
        signals: &[Signal; N],
        values: &mut [Values; N],
    ) where
        Width: Batch<N>,
    {
        let mut gains = [[0.; N]; 2];
        let mut scale = Fm::default();
        for (j, jack) in [Input::Pitch1, Input::Pitch2].into_iter().enumerate() {
            let dt = std::array::from_fn(|i| {
                let v = &mut units[i];
                gains[j][i] = v.prepare_vco(j, p, signals[i].bend);
                let fm = p.fm_depth * p.graph.sum(jack, &values[i]).clamp(-1., 1.);
                let osc = if j == 0 {
                    &mut v.primary
                } else {
                    &mut v.layers[0]
                };
                osc.prepare_frame(fm, p.saw, v.color.pitch[j], &mut scale)
            });
            let oscs = units.each_mut().map(|v| {
                if j == 0 {
                    &mut v.primary
                } else {
                    &mut v.layers[0]
                }
            });
            <Width as Batch<N>>::bank(oscs, dt);
        }
        let (a, b) = <Width as Batch<N>>::layers(
            units.each_mut().map(|v| (&mut v.primary, &mut v.layers[0])),
        );
        for i in 0..N {
            values[i][Node::Vco1 as usize] = bounded((a[i] * gains[0][i]) as f32);
            values[i][Node::Vco2 as usize] = bounded((b[i] * gains[1][i]) as f32);
        }
    }
}
