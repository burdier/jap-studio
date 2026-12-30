//! Final pass for patches that still lack harmonics after register fitting.
//! Changes to the oscillator affect the entire keyboard, so audition both notes.
use super::{
    spectrum::{Analyzer, Frame},
    voice::note,
};
use lab440_engine::devices::{
    lab440::{
        self as lab,
        graph::{Graph, Input, Node},
    },
    synth::SynthParams,
};

fn add_return(graph: &mut Graph, source: Node, amount: f32, low: bool) -> Option<()> {
    if !low {
        let main = graph.amount(source, Input::Presence);
        graph
            .connect(source, Input::Presence, (main + amount).clamp(-1., 1.))
            .ok()?;
    }
    let bass = graph.amount(source, Input::PresenceLow);
    let delta = if low { amount } else { -amount };
    graph
        .connect(source, Input::PresenceLow, (bass + delta).clamp(-1., 1.))
        .ok()
}

fn with_graph(p: &SynthParams, graph: Graph) -> SynthParams {
    let mut x = p.clone();
    x.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
        .copy_from_slice(&graph.encoded());
    x
}

pub(super) fn improve(a: &Analyzer, hi: &[Frame], lo: &[Frame], p: &SynthParams) -> SynthParams {
    let keys = [(60, 100), (48, 85)];
    let measure = |params: &SynthParams, (key, vel)| a.measure(&note(params, 48000, key, vel));
    let target = [a.measure(hi), a.measure(lo)];
    let base = keys.map(|key| measure(p, key));
    let mut best = p.clone();
    // Prefer small waveform adjustments for modest deficits. A new
    // parallel return requires at least 3 dB of missing presence.
    let deficit = |k: usize| target[k].presence() - base[k].presence();
    let needs = |k: usize| target[k].presence() > -38. && deficit(k) > 2.;
    if target.iter().any(|t| t.rms < -70.)
        || base.iter().any(|b| b.rms < -85.)
        || !(needs(0) || needs(1))
    {
        return best;
    }
    let mut score = base[0].cost(target[0]) + base[1].cost(target[1]) - 1.;
    let mut probe = |x: SynthParams| {
        if x.lab == p.lab {
            return;
        }
        let mut total = 0.;
        for (k, key) in keys.into_iter().enumerate() {
            let (b, t, y) = (base[k], target[k], measure(&x, key));
            if y.peak > 0.96
                || (y.rms - b.rms).abs() > 4.
                || (y.contour - b.contour).abs() > 5.
                || (y.presence() - t.presence()).abs() > (b.presence() - t.presence()).abs() + 0.65
                || (y.body() - t.body()).abs() > (b.body() - t.body()).abs() + 1.
                || y.cost(t) > b.cost(t) + 1.3
            {
                return;
            }
            total += y.cost(t);
        }
        if total < score {
            score = total;
            best = x;
        }
    };
    let c = lab::LabPatch::from_params(p);
    if c.sine_blend > 0.1 || c.saw < 0.1 {
        for depth in [0.06, 0.18, 0.38, 0.68] {
            let mut x = p.clone();
            x.set_param(lab::SINE_BLEND, c.sine_blend * (1. - depth));
            x.set_param(lab::SAW, c.saw.max(depth * 0.66));
            for id in [lab::MIX, lab::SECOND_MIX, lab::THIRD_MIX, lab::FOURTH_MIX] {
                x.set_param(id, p.get_param(id).max(depth * 0.6));
            }
            probe(x);
        }
    }
    for k in 0..2 {
        if deficit(k) < 3. {
            continue;
        }
        for amount in [0.025, 0.09, 0.24, 0.55, 0.90] {
            let mut graph = c.graph;
            if c.graph
                .iter()
                .filter(|w| w.to == Input::Vca)
                .all(|w| add_return(&mut graph, w.from, amount * w.amount, k == 1).is_some())
            {
                probe(with_graph(p, graph));
            }
        }
        if c.noise_level > 0.01 && c.graph.iter().any(|w| w.from == Node::Noise) {
            for amount in [0.01, 0.04, 0.14] {
                let mut graph = c.graph;
                if k == 0 && graph.connect(Node::Noise, Input::Presence, amount).is_err() {
                    continue;
                }
                if graph
                    .connect(
                        Node::Noise,
                        Input::PresenceLow,
                        if k == 0 { -amount } else { amount },
                    )
                    .is_ok()
                {
                    probe(with_graph(p, graph));
                }
            }
        }
    }
    best
}
