//! Four unison copies share a wiring order, never oscillator or filter state.
//! Follow the actual cables even when filters precede the mixer, CV is patched,
//! or the dry and driven paths meet at the VCA.
use super::super::{
    oscillator::{Fm, Oscillator},
    poly::{Lane, stage},
};
use super::*;

impl LabVoice {
    pub(in crate::audio::synth) fn tick_stack(
        units: &mut [Self; 4],
        p: &LabPatch,
        pitch: [f32; 4],
        released: bool,
        expr: Expression,
    ) -> [f32; 4] {
        let mut changed = [false; 4];
        let signals: [Signal; 4] = std::array::from_fn(|i| {
            let (bend, t, cutoff, e, repatch) = units[i].begin(p, pitch[i], released, expr);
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
            return [0.; 4];
        }
        let mut values = [[0.; Node::ALL.len()]; 4];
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
                    Self::filter_stack::<false>(units, p, &signals, &mut values)
                }
                Node::FilterB if !p.filter_b.bandpass => {
                    Self::filter_stack::<true>(units, p, &signals, &mut values)
                }
                _ => {
                    for i in 0..4 {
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

    fn filter_stack<const SECOND: bool>(
        units: &mut [Self; 4],
        p: &LabPatch,
        signals: &[Signal; 4],
        values: &mut [Values; 4],
    ) {
        let depth = units[0].routing.sweep[SECOND as usize];
        let mut input = [0.; 4];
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
        let y = stage::run::<SECOND, 4>(&mut units.each_mut(), p, &lanes, input, depth);
        let node = if SECOND { Node::FilterB } else { Node::Filter };
        for i in 0..4 {
            values[i][node as usize] = bounded(y[i] as f32);
        }
    }

    fn pair_stack(
        units: &mut [Self; 4],
        p: &LabPatch,
        signals: &[Signal; 4],
        values: &mut [Values; 4],
    ) {
        let mut gains = [[0.; 4]; 2];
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
            Oscillator::bank(oscs, dt);
        }
        let (a, b) =
            Oscillator::layers4(units.each_mut().map(|v| (&mut v.primary, &mut v.layers[0])));
        for i in 0..4 {
            values[i][Node::Vco1 as usize] = bounded((a[i] * gains[0][i]) as f32);
            values[i][Node::Vco2 as usize] = bounded((b[i] * gains[1][i]) as f32);
        }
    }
}
