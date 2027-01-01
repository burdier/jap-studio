//! Recover upper harmonics that are already present at the oscillator
//! but almost completely removed by the filters. Keep all modulation and
//! the original amp envelope. A low return confines the edit to one register.
use super::{
    spectrum::{Analyzer, Frame},
    voice::note,
};
use lab440_engine::devices::{
    lab440::{
        self as lab,
        graph::{Input, Node},
    },
    synth::SynthParams,
};

fn tap(p: &SynthParams, low: bool, amount: f32) -> Option<SynthParams> {
    let original = lab::LabPatch::from_params(p).graph;
    let mut graph = original;
    let mut total = 0.;
    for src in [Node::Vco1, Node::Vco2, Node::Vco3, Node::Vco4] {
        let gain = [false, true]
            .map(|b| original.amount(src, original.filter_input(b)))
            .into_iter()
            .sum::<f32>()
            .clamp(0., 1.);
        if gain < 0.001 {
            continue;
        }
        let send = amount * gain;
        total += send;
        if !low {
            graph
                .connect(
                    src,
                    Input::Presence,
                    original.amount(src, Input::Presence) + send,
                )
                .ok()?;
        }
        let correction = if low { send } else { -send };
        graph
            .connect(
                src,
                Input::PresenceLow,
                original.amount(src, Input::PresenceLow) + correction,
            )
            .ok()?;
    }
    if total < 0.001 {
        return None;
    }
    let mut fitted = p.clone();
    fitted.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
        .copy_from_slice(&graph.encoded());
    Some(fitted)
}
pub fn restore(
    analyzer: &Analyzer,
    reference: &[Frame],
    p: &SynthParams,
    low: bool,
) -> Option<SynthParams> {
    let (key, velocity) = if low { (48, 85) } else { (60, 100) };
    let measure = |program: &SynthParams| analyzer.measure(&note(program, 48000, key, velocity));
    let before = measure(p);
    let target = analyzer.measure(reference);
    if target.presence() - before.presence() < 3. || target.rms < -70. || before.rms < -85. {
        return None;
    }
    let mut winner = None;
    let mut best = before.cost(target) - 1.;
    for amount in [0.008, 0.025, 0.075, 0.18, 0.36] {
        let Some(candidate) = tap(p, low, amount) else {
            break;
        };
        let after = measure(&candidate);
        let score = after.cost(target);
        if after.rms > before.rms + 4. || after.peak > 0.97 {
            break;
        }
        if score < best
            && after.rms >= before.rms - 2.
            && after.presence() <= target.presence() + 1.5
            && after.presence() > before.presence() + 1.
            && (after.body() - target.body()).abs() <= (before.body() - target.body()).abs() + 1.
            && (after.contour - before.contour).abs() < 5.
        {
            best = score;
            winner = Some(candidate);
        }
    }
    winner
}
