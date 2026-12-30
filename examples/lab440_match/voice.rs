//! Candidate timbres use only ordinary controls and cables. No EQ, analysis
//! or reference playback runs in the synth. Keep note pitch and the VCA intact.
use crate::spectrum::{Analyzer, Frame, Profile};
use lab440_engine::audio::synth::NativeSynthEngine;
use lab440_engine::devices::{
    lab440::{
        self as lab,
        graph::{Input, Node},
    },
    synth::SynthParams,
};

pub fn render(p: &SynthParams, frames: usize) -> Vec<Frame> {
    note(p, frames, 60, 100)
}
pub fn note(p: &SynthParams, frames: usize, key: u8, velocity: u8) -> Vec<Frame> {
    let mut patch = p.clone();
    lab::voice_adapted_preset(&mut patch);
    let mut engine = NativeSynthEngine::new(patch, 48000);
    engine.set_tempo(120.);
    let mut out = Vec::with_capacity(frames);
    for i in 0..100 + frames / 96 {
        if i == 100 {
            engine.midi(0x90, key, velocity);
        }
        let mut l = [0.; 96];
        let mut r = l;
        engine.render(&mut l, &mut r);
        if i >= 100 {
            out.extend(l.into_iter().zip(r).map(|(x, y)| [x, y]));
        }
    }
    out
}
fn open(p: &mut SynthParams, octaves: f32) {
    let patch = lab::LabPatch::from_params(p);
    for (b, id) in [(false, lab::CUTOFF), (true, lab::B_CUTOFF)] {
        if patch.graph.filter_connected(b)
            && !matches!(
                patch.graph.filter_input(b),
                Input::FilterHP12 | Input::FilterBHP12
            )
        {
            p.set_param(
                id,
                (p.get_param(id) + octaves / (20000f32 / 30.).log2()).min(1.),
            );
        }
    }
}
fn edge(p: &mut SynthParams, depth: f32) {
    p.set_param(lab::SINE_BLEND, p.get_param(lab::SINE_BLEND) * (1. - depth));
    let saw = p.get_param(lab::SAW);
    p.set_param(lab::SAW, saw + depth * (0.24 - saw));
    for id in [lab::MIX, lab::SECOND_MIX, lab::THIRD_MIX, lab::FOURTH_MIX] {
        let mix = p.get_param(id);
        p.set_param(id, mix + depth * (1. - mix));
    }
}
// A small parallel tap restores articulation after a deep filter sweep.
// Preserve routing proportions, including VCOs shared by both filters.
fn parallel(p: &mut SynthParams, amount: f32) {
    let mut g = lab::LabPatch::from_params(p).graph;
    let jacks = [g.filter_input(false), g.filter_input(true)];
    for src in [Node::Vco1, Node::Vco2, Node::Vco3, Node::Vco4] {
        let send = jacks.map(|dst| g.amount(src, dst)).into_iter().sum::<f32>();
        if send > 0. {
            let dry = g.amount(src, Input::Mix);
            if g.connect(src, Input::Mix, (dry + send * amount).min(1.))
                .is_err()
            {
                return;
            }
        }
    }
    p.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
        .copy_from_slice(&g.encoded());
}
fn audible(profile: Profile, original: Profile) -> bool {
    profile.rms.is_finite()
        && profile.peak < 1.
        && profile.rms >= original.rms - 6.
        && profile.rms <= (original.rms + 9.).max(-30.)
        && profile.peak <= original.peak.max(0.60) * 1.16
}
pub fn fit(
    analyzer: &Analyzer,
    reference: &[Frame],
    baseline: &SynthParams,
    converted: &SynthParams,
) -> SynthParams {
    let target = analyzer.measure(reference);
    let before = render(baseline, 48000);
    let initial = analyzer.measure(&before);
    if !initial.needs_work(target) {
        return baseline.clone();
    }
    // Compare candidates on the first 400 ms, then verify the winner over
    // the full second. A slow attack needs the longer window throughout.
    let n = if initial.contour > 6. || target.contour > 6. {
        48000
    } else {
        19200
    };
    let want = analyzer.measure(&reference[..n]);
    let base = analyzer.measure(&before[..n]);
    let mut best = baseline.clone();
    let mut cost = base.cost(want);
    let mut test = |candidate: SynthParams, penalty: f32, best: &mut SynthParams| {
        if candidate.lab == best.lab || candidate.lab == baseline.lab {
            return;
        }
        let now = analyzer.measure(&render(&candidate, n));
        let score = now.cost(want) + penalty;
        if score < cost && audible(now, base) {
            *best = candidate;
            cost = score;
        }
    };
    test(converted.clone(), 0., &mut best);
    let start = best.clone();
    let g = lab::LabPatch::from_params(&start).graph;
    if g.filter_connected(false) || g.filter_connected(true) {
        for octaves in [0.6, 1.35, 2.3] {
            let mut p = start.clone();
            open(&mut p, octaves);
            test(p, 0.35 * octaves, &mut best);
        }
        for amount in [0.055, 0.22] {
            let mut p = start.clone();
            parallel(&mut p, amount);
            test(p, 0.8, &mut best);
        }
    }
    let start = best.clone();
    for depth in [0.22, 0.56, 0.90] {
        let mut p = start.clone();
        edge(&mut p, depth);
        test(p, 1.2 * depth, &mut best);
    }
    if start.get_param(lab::SATURATION) > 0. {
        let mut p = best.clone();
        p.set_param(
            lab::SATURATION,
            (p.get_param(lab::SATURATION) + 0.27).min(1.),
        );
        test(p, 0.65, &mut best);
    }
    if best.lab == baseline.lab {
        return best;
    }
    let after = analyzer.measure(&render(&best, 48000));
    let body_error = |v: Profile| (v.body() - target.body()).abs();
    let presence_error = |v: Profile| (v.presence() - target.presence()).abs();
    if audible(after, initial)
        && after.cost(target) + 1. < initial.cost(target)
        && body_error(after) <= body_error(initial) + 2.
        && presence_error(after) <= presence_error(initial) + 1.
        && after.presence() <= target.presence().max(initial.presence()) + 2.5
    {
        best
    } else {
        baseline.clone()
    }
}
