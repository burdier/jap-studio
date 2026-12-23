//! Identify a recurring hat in the loop, then estimate its contribution at
//! each onset. The scratch signal is only used for snare analysis.

use super::{Complex32, Hit, TAU};

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(super) fn suppress_hats(
    input: &[[f32; 2]],
    rate: u32,
    onsets: &[(usize, f32)],
) -> Option<Vec<[f32; 2]>> {
    if onsets.len() < 4 {
        return None;
    }
    let hop = (rate as usize + 500) / 1000;
    let len = hop * 24;
    let mut best = (0., 0, 0);
    // A second difference emphasizes metal transients. Scale its spacing
    // at high sample rates. Search the timing without assuming a grid.
    let lag = (rate as usize / 48000).max(1);
    let diff =
        |i: usize, ch: usize| input[i][ch] - 2. * input[i + lag][ch] + input[i + lag * 2][ch];
    for &(frame, _) in onsets {
        if frame + len + lag * 2 > input.len() {
            continue;
        }
        for ch in 0..2 {
            let mut high = 0.;
            let mut total = 0.;
            for i in frame..frame + len {
                high += diff(i, ch).powi(2);
                total += input[i][ch].powi(2);
            }
            let score = high / total.max(1e-10);
            if score > best.0 {
                best = (score, frame, ch);
            }
        }
    }
    let (score, start, ch) = best;
    if score < 0.08 {
        return None;
    }
    let fingerprint: Vec<_> = (start..start + len).map(|i| diff(i, ch)).collect();
    let energy = dot(&fingerprint, &fingerprint);
    if energy < 1e-8 {
        return None;
    }
    let mut matches = Vec::new();
    let mut scratch = Vec::new();
    for &(frame, _) in onsets {
        let from = frame.saturating_sub(hop);
        let to = (frame + hop + len).min(input.len() - lag * 2);
        if to < from + len {
            continue;
        }
        scratch.clear();
        scratch.extend((from..to).map(|i| diff(i, ch)));
        let mut best = (0., 0);
        // Stride the probe at high rates, then recompute the winning gain
        // on the complete waveform. Limit work on long 192/384 kHz clips.
        let stride = lag * lag;
        for (idx, w) in scratch.windows(len).enumerate() {
            let product = fingerprint
                .iter()
                .zip(w)
                .step_by(stride)
                .map(|(a, b)| a * b)
                .sum::<f32>();
            if product > best.0 {
                best = (product, idx);
            }
        }
        let window = &scratch[best.1..best.1 + len];
        let product = dot(&fingerprint, window);
        let rho = product / (energy * dot(window, window)).max(1e-24).sqrt();
        if rho > 0.40 {
            matches.push((from + best.1, product / energy));
        }
    }
    if matches.len() < 3 || matches.len() * 2 < onsets.len() {
        return None;
    }
    // Require a fingerprint shared across different drum combinations.
    let base = input[start..start + len]
        .iter()
        .map(|x| x[ch] * x[ch])
        .sum::<f32>();
    let shared = matches
        .iter()
        .filter(|&&(f, g)| {
            let power = input[f..f + len].iter().map(|x| x[ch] * x[ch]).sum::<f32>();
            power > base * g * g * 1.75
        })
        .count();
    if shared < 2 {
        return None;
    }
    // A later drum can fall inside the tail of the original reference.
    // Choose the least contaminated repetition across both channels.
    let tail = hop * 78;
    let cost = |(frame, gain): &(usize, f32)| {
        let end = frame + tail;
        if end > input.len() {
            return f32::INFINITY;
        }
        input[*frame..end]
            .iter()
            .flatten()
            .map(|v| v * v)
            .sum::<f32>()
            / gain.powi(2)
    };
    let &(start, reference_gain) = matches.iter().min_by(|a, b| cost(a).total_cmp(&cost(b)))?;
    if start + tail > input.len() || reference_gain <= 0. {
        return None;
    }
    let mut result = input.to_vec();

    for (frame, scale) in matches {
        let scale = scale / reference_gain;
        for (i, (dest, src)) in result[frame..]
            .iter_mut()
            .zip(&input[start..start + tail])
            .enumerate()
        {
            let scale = scale * ((tail - i) as f32 / (10 * hop) as f32).min(1.);
            for c in 0..2 {
                dest[c] -= scale * src[c];
            }
        }
    }
    Some(result)
}

// Residual attacks must be close to an actual onset. Cancellation can
// otherwise turn the return of a cymbal tail into a new hit.
pub(super) fn residual_onsets(
    input: &[[f32; 2]],
    rate: u32,
    onsets: &[(usize, f32)],
) -> Vec<(usize, f32)> {
    let mut residual = super::super::detect(input, rate);
    let radius = rate as usize * 44 / 1000;
    residual.retain(|(frame, _)| {
        let first = onsets.partition_point(|(p, _)| p.saturating_add(radius) < *frame);
        onsets
            .get(first)
            .is_some_and(|(p, _)| p.abs_diff(*frame) <= radius)
    });
    residual
}

// Kick bleed in the snare band is phase-sensitive. Find the alignment
// in the bass first, then apply the same delay to the overlapping mids.
pub(super) fn remove_kick(hits: &mut [Hit], hz: f32, low_bin: usize, mid_bin: usize) {
    let weight = |h: &Hit| h.bass.sqrt() * (h.bass / h.total.max(1e-20)).powi(4);
    let Some(seed) = hits
        .iter()
        .filter(|h| h.bass_drum() || (h.bass > 0.16 * h.total && h.wire < 0.016 * h.total))
        .max_by(|a, b| weight(a).total_cmp(&weight(b)))
    else {
        return;
    };
    let leak = seed.spectrum.clone();
    let norm = seed.bass.max(1e-20);
    let rotation = |index: usize, offset: i32| {
        Complex32::from_polar(1., TAU * (index as f32 * hz) * (offset as f32 * 0.0000625))
    };
    // ±2 ms around the detected onset, in sixteenths of a millisecond.
    let phases: Vec<_> = (-32..=32)
        .map(|offset| {
            let v: Vec<_> = seed
                .low
                .iter()
                .enumerate()
                .map(|(i, x)| (*x * rotation(low_bin + i % (seed.low.len() / 2), offset)).conj())
                .collect();
            (offset, v)
        })
        .collect();
    for h in hits {
        let mut best = (0, 0.);
        for (offset, v) in &phases {
            let scale = v.iter().zip(&h.low).map(|(a, b)| (a * b).re).sum::<f32>() / norm;
            if scale > best.1 {
                best = (*offset, scale);
            }
        }
        let (offset, scale) = best;
        if scale * scale * norm > h.bass * 0.80 {
            for (i, (x, y)) in h.spectrum.iter_mut().zip(&leak).enumerate() {
                *x -= (*y * rotation(mid_bin + i % (leak.len() / 2), offset)) * scale;
            }
        }
    }
}

pub(super) fn credible(seed: &Hit, hits: &[Hit], norm: f32, cleaned: bool) -> bool {
    if cleaned {
        // Reject remnants more than about 38 dB below the strongest hit.
        let peak = hits.iter().map(|h| h.total).fold(0f32, f32::max);
        if norm * norm < 0.00015 * peak {
            return false;
        }
    }
    // Require a drum-like spectrum even after cancelling a shared hat.
    // A dark cymbal can have a strong mid resonance or a low pitched ring.
    let hollow = seed.early < 0.10 && seed.wire < 0.26 * seed.total && seed.core < 0.5 * seed.total;
    let mid = seed.body - seed.core + seed.wire;
    let split = seed.high > 0.21 * seed.total
        && mid < 0.13 * seed.total
        && seed.early < 0.61
        && seed.core < 0.54 * seed.total;
    let ringing = seed.body - seed.core > 0.45 * seed.total && seed.wire < 0.24 * seed.total;
    !split && (cleaned || !(hollow || ringing))
}
