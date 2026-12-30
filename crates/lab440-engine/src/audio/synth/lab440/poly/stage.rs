//! Run one complete VCF across four voices. In series the second stage
//! consumes the first stage's decimated, saturated, rounded output.
use super::super::{
    filter::{self, Response},
    ladder,
};
use super::{LabPatch, LabVoice, Lane};

#[inline]
fn circuit<const SECOND: bool>(voice: &mut LabVoice) -> &mut filter::Vcf {
    if SECOND {
        &mut voice.vcf_b
    } else {
        &mut voice.vcf_a
    }
}

pub(in crate::audio::synth::lab440) fn run<const SECOND: bool, const N: usize>(
    voices: &mut [&mut LabVoice; N],
    p: &LabPatch,
    lanes: &[Lane; N],
    input: [f64; N],
    sweep: f32,
) -> [f64; N]
where
    super::Width: super::Batch<N>,
{
    let c = filter::settings(p, SECOND);
    let mut switched = [false; N];
    let mut x = [[0.; N]; 2];
    let mut g = [0.; N];
    let mut resonance = [0.; N];
    let mut bias = [ladder::Bias::default(); N];
    let mut u = [[0.; N]; 2];
    let mut v = [[0.; N]; 2];
    for i in 0..N {
        let voice = &mut voices[i];

        if voice.done {
            continue;
        }
        let rate = if c.hq { voice.rate * 2. } else { voice.rate };
        let vcf = circuit::<SECOND>(voice);
        let (_, changed, res) =
            vcf.prepare_filter(p, lanes[i].time, lanes[i].cv, sweep as f64, lanes[i].res_cv);
        switched[i] = changed;
        let input = input[i];

        if c.ladder {
            bias[i] = ladder::Bias::new(
                vcf.cutoff,
                res,
                rate,
                c.drive as f64,
                c.filter_cap as f64,
                c.temperature as f64,
            );
        } else {
            vcf.classic.update(vcf.cutoff, rate, c.drive);
            g[i] = vcf.classic.g;
            resonance[i] = res;
            for stage in 0..2 {
                u[stage][i] = vcf.filter[stage].u;
                v[stage][i] = vcf.filter[stage].v;
            }
        }
        if c.hq {
            let pair = vcf.pair.up(input);
            x[0][i] = pair[0];
            x[1][i] = pair[1];
        } else {
            x[0][i] = input;
        }
    }
    if c.ladder {
        // A silent lane still needs a valid thermal voltage when
        // another note is released on this exact sample.
        if let Some(valid) = bias
            .iter()
            .enumerate()
            .find_map(|(i, b)| (!voices[i].done).then_some(*b))
        {
            for i in 0..N {
                if voices[i].done {
                    bias[i] = valid;
                }
            }
            <super::Width as super::Batch<N>>::ladder(
                voices.each_mut().map(|s| &mut circuit::<SECOND>(s).ladder),
                &mut x,
                bias,
                c.hq,
            );
        }
    } else {
        cascade(
            &mut x,
            &mut u,
            &mut v,
            g,
            resonance,
            c.hq,
            Response::for_patch(p, SECOND),
        );
    }
    std::array::from_fn(|i| {
        let voice = &mut voices[i];
        if voice.done {
            return 0.;
        }
        let vcf = circuit::<SECOND>(voice);
        if !c.ladder {
            for stage in 0..2 {
                vcf.filter[stage].u = u[stage][i];
                vcf.filter[stage].v = v[stage][i];
            }
        }
        let drive = |x: f64| {
            if c.ladder { x } else { vcf.classic.saturate(x) }
        };
        let mut y = drive(x[0][i]);
        if c.hq {
            y = vcf.pair.down(y, drive(x[1][i]));
        }
        vcf.finish_filter(y, switched[i])
    })
}

// Pack independent voices, keeping the same division and rounding order
// as Filter::step. The second HQ step sees the updated capacitors.
#[inline(never)]
fn cascade<const N: usize>(
    x: &mut [[f64; N]; 2],
    u: &mut [[f64; N]; 2],
    v: &mut [[f64; N]; 2],
    g: [f64; N],
    resonance: [f64; N],
    hq: bool,
    response: Response,
) {
    let k = resonance.map(|r| 1. / (0.5 + 2. * r));
    let denominators = [
        g.map(|g| 1. + g * (g + 2.)),
        std::array::from_fn(|i| 1. + g[i] * (g[i] + k[i])),
    ];
    for sample in x.iter_mut().take(if hq { 2 } else { 1 }) {
        for stage in usize::from(response != Response::Low24)..2 {
            for i in 0..N {
                let band =
                    (u[stage][i] + g[i] * (sample[i] - v[stage][i])) / denominators[stage][i];
                let low = v[stage][i] + g[i] * band;
                u[stage][i] = 2. * band - u[stage][i];
                v[stage][i] = 2. * low - v[stage][i];
                sample[i] = if response == Response::High12 {
                    sample[i] - low - k[i] * band
                } else {
                    low
                };
            }
        }
    }
}
