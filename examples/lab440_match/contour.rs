//! Fit two parallel VCA sends from the entire held note. At each FFT bin
//! the predicted energy of dry + b * body + p * presence is quadratic.
//! Integrate its six terms once, then audition the winner on the real synth.
use super::{
    spectrum::{Analyzer, Frame, Profile},
    voice::render,
};
use lab440_engine::devices::{
    lab440::{self as lab, graph::Input},
    synth::SynthParams,
};
use realfft::num_complex::Complex32 as Complex;
use std::f32::consts::PI;
type Terms = [f32; 6];

pub(super) fn transfer(f: f32, center: f32, q: f32) -> Complex {
    let ratio = (PI * f / 48000.).tan() / (PI * center / 48000.).tan();
    Complex::new(0., ratio / q) / Complex::new(1. - ratio * ratio, ratio / q)
}
pub(super) fn predict(spectrum: &[f32]) -> [Terms; 6] {
    let mut total = [[0.; 6]; 6];
    for (j, &power) in spectrum.iter().enumerate().skip(1) {
        let f = j as f32 * 24000. / (spectrum.len() - 1) as f32;
        if f >= 12000. {
            break;
        }
        let band = super::spectrum::band(f as usize);
        let b = transfer(f, 360., 0.75) * 2.;
        let p = transfer(f, 2700., 0.95) * 5.;
        let terms = [
            1.,
            2. * b.re,
            2. * p.re,
            b.norm_sqr(),
            2. * (b * p.conj()).re,
            p.norm_sqr(),
        ];
        for (sum, v) in total[band].iter_mut().zip(terms) {
            *sum += power * v;
        }
    }
    total
}
fn choose(
    analyzer: &Analyzer,
    audio: &[Frame],
    prior: Profile,
    target: Profile,
) -> Option<[f32; 3]> {
    let power = analyzer.power(audio);
    let model = predict(&power);
    let total = model.iter().map(|x| x[0]).sum::<f32>();
    let mut best = prior.cost(target) - 0.8;
    let mut winner = None;
    // A signed return may gently scoop the low mids. Limit negative amounts
    // to avoid a notch and preserve a substantial direct fundamental.
    for b in [-0.23, -0.15, -0.08, 0., 0.10, 0.22, 0.4, 0.65, 1.] {
        for p in [
            0., 0.05, 0.10, 0.16, 0.24, 0.35, 0.50, 0.72, 1., 1.4, 2., 3.,
        ] {
            let w = [1., b, p, b * b, b * p, p * p];
            let bands = model.map(|poly| poly.into_iter().zip(w).map(|(a, k)| a * k).sum::<f32>());
            let energy = bands.iter().sum::<f32>();
            let norm = (total / energy).sqrt().min(1.);
            if norm < 0.28 || p * norm > 1. {
                continue;
            }
            let mut next = Profile {
                bands: bands.map(|x| x / energy),
                ..prior
            };
            let change = next.presence() - prior.presence();
            next.onset += change;
            next.held += change;
            let score = next.cost(target) + 0.75 * p + 1.8 * b.abs();
            if score < best {
                best = score;
                winner = Some([norm, norm * b, norm * p]);
            }
        }
    }
    winner
}
pub(super) fn sends(p: &SynthParams, [dry, body, edge]: [f32; 3]) -> Option<SynthParams> {
    let original = lab::LabPatch::from_params(p).graph;
    if original.connected(Input::Body) || original.connected(Input::Presence) {
        return None;
    }
    let mut g = original;
    for w in original.iter().filter(|w| w.to == Input::Vca) {
        for (jack, k) in [
            (Input::Vca, dry),
            (Input::Body, body),
            (Input::Presence, edge),
        ] {
            g.connect(w.from, jack, k * w.amount).ok()?;
        }
    }
    let mut out = p.clone();
    out.lab[lab::offset(lab::WIRE_BASE)..lab::offset(lab::CUSTOM_GRAPH)]
        .copy_from_slice(&g.encoded());
    Some(out)
}
pub fn refine(analyzer: &Analyzer, reference: &[Frame], p: &SynthParams) -> Option<SynthParams> {
    let audio = render(p, 48000);
    let before = analyzer.measure(&audio);
    let target = analyzer.measure(reference);
    if !before.needs_work(target) {
        return None;
    }
    let fitted = sends(p, choose(analyzer, &audio, before, target)?)?;
    let after = analyzer.measure(&render(&fitted, 48000));
    if after.peak >= 0.98
        || (after.rms - before.rms).abs() > 3.
        || (after.contour - before.contour).abs() > 6.
        || (after.body() - target.body()).abs() > (before.body() - target.body()).abs() + 1.
        || (after.presence() - target.presence()).abs()
            > (before.presence() - target.presence()).abs() + 0.35
        || after.cost(target) + 0.6 >= before.cost(target)
    {
        return None;
    }
    Some(fitted)
}
