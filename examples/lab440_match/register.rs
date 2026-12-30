//! Estimate the low-register send levels without changing the reference
//! octave. Eliminate the current sends in the frequency domain, fit the
//! new pair, and verify their effect after saturation and stereo returns.
use super::{
    contour::{predict, transfer},
    spectrum::{Analyzer, Frame, Profile},
    voice::note,
};
use lab440_engine::devices::{
    lab440::{
        self as lab,
        graph::{Graph, Input},
    },
    synth::SynthParams,
};

fn candidate(
    power: &mut [f32],
    graph: &Graph,
    prior: Profile,
    target: Profile,
) -> Option<[f32; 2]> {
    let main = graph
        .iter()
        .filter(|w| w.to == Input::Vca)
        .max_by(|a, b| a.amount.abs().total_cmp(&b.amount.abs()))?;
    let ratio = |input| graph.amount(main.from, input) / main.amount;
    let body = ratio(Input::Body);
    let edge = ratio(Input::Presence);
    let nyquist = (power.len() - 1) as f32;
    let original = power.iter().take(power.len() / 2).skip(1).sum::<f32>();
    for (j, x) in power.iter_mut().enumerate().skip(1) {
        let f = 24000. * j as f32 / nyquist;
        let response =
            transfer(f, 360., 0.75) * (2. * body) + transfer(f, 2700., 0.95) * (5. * edge) + 1.;
        *x /= response.norm_sqr().max(0.1);
    }
    let model = predict(power);
    let mut best = prior.cost(target) - 0.85;
    let mut winner = None;
    for b in [
        -0.23, -0.15, -0.08, 0., 0.08, 0.18, 0.32, 0.5, 0.8, 1.2, body,
    ] {
        for p in [
            -0.085, -0.04, 0., 0.05, 0.12, 0.22, 0.35, 0.55, 0.8, 1., 1.35, 1.8, 2.5, 3.5, edge,
        ] {
            let diff = [b - body, p - edge];
            if diff.iter().any(|x| x.abs() * main.amount.abs() > 1.) {
                continue;
            }
            let w = [1., b, p, b * b, b * p, p * p];
            let bands = model.map(|poly| poly.into_iter().zip(w).map(|(a, k)| a * k).sum::<f32>());
            let energy = bands.iter().sum::<f32>();
            let gain = 10. * (energy / original).log10();
            if gain.abs() > 4.0 {
                continue;
            }
            let mut next = Profile {
                bands: bands.map(|x| x / energy),
                ..prior
            };
            let change = next.presence() - prior.presence();
            next.onset += change;
            next.held += change;
            let score =
                next.cost(target) + gain.abs() * 0.32 + diff[0].abs() + diff[1].abs() * 0.48;
            if score < best {
                best = score;
                winner = Some(diff);
            }
        }
    }
    winner
}

fn low_sends(p: &SynthParams, coefficients: [f32; 2]) -> Option<SynthParams> {
    let original = lab::LabPatch::from_params(p).graph;
    if original.connected(Input::BodyLow) || original.connected(Input::PresenceLow) {
        return None;
    }
    let mut graph = original;
    for w in original.iter().filter(|w| w.to == Input::Vca) {
        for (jack, k) in [Input::BodyLow, Input::PresenceLow]
            .into_iter()
            .zip(coefficients)
        {
            graph.connect(w.from, jack, k * w.amount).ok()?;
        }
    }
    let mut fitted = p.clone();
    fitted.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
        .copy_from_slice(&graph.encoded());
    Some(fitted)
}
pub fn refine(analyzer: &Analyzer, reference: &[Frame], p: &SynthParams) -> Option<SynthParams> {
    let audio = note(p, 48000, 48, 85);
    let before = analyzer.measure(&audio);
    let target = analyzer.measure(reference);
    if before.rms < -85. || target.rms < -70. || before.cost(target) < 3. {
        return None;
    }
    let graph = lab::LabPatch::from_params(p).graph;
    let adjustment = candidate(&mut analyzer.power(&audio), &graph, before, target)?;
    let fitted = low_sends(p, adjustment)?;
    let after = analyzer.measure(&note(&fitted, 48000, 48, 85));
    if after.peak >= 0.98
        || (after.rms - before.rms).abs() > 4.5
        || (after.contour - before.contour).abs() > 6.
        || (after.body() - target.body()).abs() > (before.body() - target.body()).abs() + 0.75
        || (after.presence() - target.presence()).abs()
            > (before.presence() - target.presence()).abs() + 0.4
        || after.cost(target) + 0.75 >= before.cost(target)
    {
        return None;
    }
    Some(fitted)
}
