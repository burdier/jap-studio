//! Offline kick and snare isolation. Inspect the drum body after the click,
//! then project each attack onto the strongest clear example in this loop.
mod snare;
use super::Focus;
use realfft::{RealFftPlanner, num_complex::Complex32};
use std::f32::consts::TAU;

struct Hit {
    frame: usize,
    spectrum: Vec<Complex32>,
    bass: f32,
    body: f32,
    wire: f32,
    total: f32,
    prev: f32,
    low: Vec<Complex32>,
    // Share of attack power in the snare fundamental band (135–460 Hz).
    early: f32,
    high: f32, // above 6 kHz
    core: f32, // 135–460 Hz in the longer window
}

impl Hit {
    fn bass_drum(&self) -> bool {
        (self.bass > 0.29 * self.total
            || self.bass > 0.18 * self.total && self.wire < self.bass * 0.06)
            && self.bass > 0.24 * self.body
    }
    fn clear(&self, kick: bool) -> bool {
        if kick {
            self.bass_drum()
        } else {
            !self.bass_drum()
                && !(self.bass > 0.16 * self.total
                    && self.wire < 0.016 * self.total
                    && self.body > 0.66 * self.total)
                && (self.bass < 0.68 * self.body || self.early > 0.24)
                && (self.early > 0.20
                    || self.body > 0.16 * self.total
                    || self.wire > 0.20 * self.total && self.bass < 0.12 * self.total)
        }
    }

    fn strength(&self, kick: bool) -> f32 {
        if kick {
            self.bass
        } else {
            self.body + self.wire * 0.25
        }
    }
}

/// The first sound in a cluster can be a hat, several milliseconds
/// ahead of the drum. Localize the rise in the selected drum's band.
fn refine(input: &[[f32; 2]], rate: u32, frame: usize, kick: bool) -> usize {
    let hop = (rate as f32 / 1000.).round() as usize;
    let coeff = |hz: f32| 1. - (-TAU * hz / (rate as f32)).exp();
    let a = coeff(if kick { 240. } else { 1200. });
    let b = coeff(if kick { 22. } else { 175. });
    let mut state = [[0.; 4]; 2];
    let start = frame.saturating_sub(10 * hop);
    let end = (frame + 42 * hop).min(input.len());
    let mut energy = [0f32; 52];
    for (i, chunk) in input[start..end].chunks(hop).enumerate() {
        for x in chunk {
            for (s, v) in state.iter_mut().zip(x) {
                s[0] += a * (v - s[0]);
                s[1] += a * (s[0] - s[1]);
                s[2] += a * (s[1] - s[2]);
                s[3] += b * (s[2] - s[3]);
                energy[i] += (s[2] - s[3]).powi(2);
            }
        }
    }
    let n = (frame - start) / hop;
    let e = &energy[n..n + 42];
    let peak = e.iter().copied().fold(0f32, f32::max);
    let Some(pos) = e.iter().position(|v| *v >= peak * 0.048) else {
        return frame;
    };
    if pos < 7 || !e[2..pos].windows(2).any(|w| w[0] + w[1] < peak * 0.005) {
        return frame;
    }
    let mut onset = pos;
    while onset > 0 && e[onset - 1] > peak * 0.004 {
        onset -= 1;
    }
    frame + onset.saturating_sub(usize::from(kick)) * hop
}

pub(super) fn detect(input: &[[f32; 2]], rate: u32, focus: Focus) -> Vec<(usize, f32)> {
    let kick = focus == Focus::Kick;
    let onsets = super::detect(input, rate);
    if onsets.len() < 2 {
        return vec![];
    }
    let cleaned = if kick {
        None
    } else {
        snare::suppress_hats(input, rate, &onsets)
    };
    let raw = input;
    let input = cleaned.as_deref().unwrap_or(input);
    let onsets = if cleaned.is_some() {
        snare::residual_onsets(input, rate, &onsets)
    } else {
        onsets
    };
    let len = (rate as usize * 64 / 1000).next_power_of_two();
    let hz = rate as f32 / len as f32;
    let mut planner = RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(len);
    let mut data = fft.make_input_vec();
    let mut freq = fft.make_output_vec();
    let mut scratch = fft.make_scratch_vec();
    let window: Vec<_> = (0..rate as usize * 64 / 1000)
        .map(|i| {
            let x = (i as f32 / rate as f32 + 0.002) / 0.066;
            (0.5 - 0.5 * (TAU * x).cos()) / rate as f32
        })
        .collect();
    // The snare head can decay before the longer window reaches its peak.
    let attack_len = if kick { 0 } else { rate as usize * 14 / 1000 };
    let early_win: Vec<_> = (0..attack_len)
        .map(|i| {
            let t = (i as f32 / rate as f32 + 0.002) / 0.016;
            (0.5 - 0.5 * (TAU * t).cos()) / rate as f32
        })
        .collect();
    let bin = |f: f32| (f / hz).ceil() as usize;
    let band = if kick {
        bin(25.)..bin(135.)
    } else {
        bin(145.)..bin(2700.)
    };
    // Keep channels separate to preserve panned and out-of-phase drums.
    let mut hits = Vec::with_capacity(onsets.len());
    for (frame, _) in onsets {
        let frame = refine(input, rate, frame, kick);
        let mut e = [0f32; 4];
        let mut prev = 0.;
        let mut low = Vec::new();
        let mut attack = [0f32; 2];
        let mut hi = 0.;
        let mut core = 0.;

        let early_len = early_win.len().min(input.len() - frame);
        let energy = |x: &[[f32; 2]]| {
            x[frame..frame + early_len]
                .iter()
                .flatten()
                .map(|v| v * v)
                .sum::<f32>()
        };
        if cleaned.is_some() && energy(input) < 0.02 * energy(raw) {
            continue;
        }
        let mut spectrum = Vec::with_capacity(2 * band.len());
        for ch in 0..2 {
            data.fill(0.);
            for ((v, w), s) in data.iter_mut().zip(&window).zip(&input[frame..]) {
                *v = s[ch] * w;
            }
            if fft
                .process_with_scratch(&mut data, &mut freq, &mut scratch)
                .is_err()
            {
                return vec![];
            }
            for (i, x) in freq.iter().enumerate().skip(bin(25.)) {
                let f = i as f32 * hz;
                let k = if f < 135. {
                    0
                } else if f < 900. {
                    1
                } else if f < 3500. {
                    2
                } else {
                    3
                };
                e[k] += x.norm_sqr();
            }
            if !kick {
                hi += freq[bin(6000.).min(freq.len())..]
                    .iter()
                    .map(|x| x.norm_sqr())
                    .sum::<f32>();
                core += freq[bin(135.)..bin(460.)]
                    .iter()
                    .map(|x| x.norm_sqr())
                    .sum::<f32>();
                low.extend_from_slice(&freq[bin(25.)..bin(135.)]);
            }
            spectrum.extend_from_slice(&freq[band.clone()]);
            data.fill(0.);
            let n = window.len().min(frame);
            for ((v, w), s) in data[window.len() - n..]
                .iter_mut()
                .zip(&window[window.len() - n..])
                .zip(&input[frame - n..frame])
            {
                *v = s[ch] * w;
            }
            if fft
                .process_with_scratch(&mut data, &mut freq, &mut scratch)
                .is_err()
            {
                return vec![];
            }
            prev += freq[band.clone()].iter().map(|x| x.norm_sqr()).sum::<f32>();
            if !kick {
                data.fill(0.);
                for (i, d) in data[..early_len].iter_mut().enumerate() {
                    *d = input[frame + i][ch] * early_win[i];
                }
                if fft
                    .process_with_scratch(&mut data, &mut freq, &mut scratch)
                    .is_err()
                {
                    return vec![];
                }
                let moment =
                    |a: usize, b: usize| freq[a..b].iter().map(|x| x.norm_sqr()).sum::<f32>();
                attack[0] += moment(bin(135.), bin(460.));
                attack[1] += moment(bin(25.), freq.len());
            }
        }
        hits.push(Hit {
            frame,
            prev,
            low,
            early: attack[0] / attack[1].max(1e-18),
            high: hi,
            core,
            spectrum,
            bass: e[0],
            body: e[1],
            wire: e[2],
            total: e.iter().sum(),
        });
    }
    if !kick {
        snare::remove_kick(&mut hits, hz, bin(25.), band.start);
    }
    match_hits(&hits, kick, cleaned.is_some(), hz, band)
}

fn match_hits(
    hits: &[Hit],
    kick: bool,
    cleaned: bool,
    hz: f32,
    band: std::ops::Range<usize>,
) -> Vec<(usize, f32)> {
    let power = |h: &Hit| h.spectrum.iter().map(|x| x.norm_sqr()).sum::<f32>();
    let clarity = |h: &Hit| power(h) * h.strength(kick) / h.total.max(1e-20);
    let Some(seed) = hits
        .iter()
        .filter(|h| h.clear(kick))
        .max_by(|a, b| clarity(a).total_cmp(&clarity(b)))
    else {
        return vec![];
    };

    let norm = power(seed).sqrt();
    // A strong early membrane transient can leave little midrange in
    // the sustain. Keep the usual threshold for kicks and other hits.
    let min_share = if !kick && seed.early > 0.19 {
        0.004
    } else {
        0.045
    };
    if norm <= 1e-7 || norm * norm < min_share * seed.total {
        return vec![];
    }
    if !kick && !snare::credible(seed, hits, norm, cleaned) {
        return vec![];
    }
    // Fractional window alignment keeps coincident clicks from changing
    // the accent merely because the onset detector works in 1 ms hops.
    let templates: Vec<Vec<_>> = (-16..=16)
        .map(|j| {
            let offset = j as f32 * 0.000125;
            seed.spectrum
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    let f = (band.start + i % band.len()) as f32 * hz;
                    x.conj() * Complex32::from_polar(1. / norm, TAU * f * offset)
                })
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    for h in hits {
        let level = power(h).sqrt();
        if level < norm * 0.08 || level * level < h.prev * if kick { 1.06 } else { 0.80 } {
            continue;
        }
        let projection = templates
            .iter()
            .map(|t| {
                t.iter()
                    .zip(&h.spectrum)
                    .map(|(a, b)| (a * b).re)
                    .sum::<f32>()
            })
            .fold(0f32, f32::max);
        let confidence = if kick {
            0.82
        } else if h.bass_drum() {
            0.70
        } else {
            0.56
        };
        if projection > level * confidence && projection > norm * 0.092 {
            out.push((h.frame, projection));
        }
    }
    // If the same bright sample plays on most hits in a mixed kit,
    // its pulse is more likely to belong to the hats.
    if !kick
        && hits.len() >= 6
        && out.len() * 3 >= hits.len() * 2
        && seed.body < seed.total * 0.50
        && !cleaned
        && hits.iter().any(|h| h.bass_drum())
    {
        return vec![];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Focus, analyze};
    use elevate::musical::{groove::Grid, time::Meter};
    use std::f32::consts::TAU;

    // Hats on every step, one shared downbeat and syncopated kicks.
    fn pattern(sr: usize, kick: f32, snare: f32, hats: f32) -> Vec<[f32; 2]> {
        let mut frames = vec![[0.; 2]; sr * 2];
        for (step, chunk) in frames.chunks_mut(sr / 4).enumerate() {
            let shift = if step % 2 == 1 { sr / 24 } else { 0 };
            for (i, x) in chunk.iter_mut().skip(shift).enumerate() {
                let t = i as f32 / sr as f32;
                let k = kick
                    * [0.32, 0., 0., 0.18, 0.24, 0., 0., 0.16][step]
                    * (TAU * 66. * t).sin()
                    * (-t * 20.).exp();
                let s = snare
                    * [0., 0.22, 0.34, 0., 0.18, 0., 0.27, 0.][step]
                    * ((TAU * 198. * t).sin() + 0.42 * (TAU * 1745. * t).sin())
                    * (-t * 31.).exp();
                let h = hats * 0.13 * (TAU * 7900. * t).sin() * (-t * 70.).exp();
                *x = [k + s + h, k - s + h];
            }
        }
        frames
    }

    #[test]
    fn separate_drum_accents_and_keep_shared_hit() {
        for sr in [44100, 48000, 96000] {
            for (focus, k, s, expected) in [
                (Focus::Kick, 1., 0., [0, 3, 4, 7]),
                (Focus::Snare, 0., 1., [1, 2, 4, 6]),
            ] {
                let read = |a, b, c| {
                    analyze(
                        focus,
                        "test",
                        &pattern(sr, a, b, c),
                        sr as u32,
                        Meter::default(),
                        120.,
                        1,
                        Grid::Eighth,
                    )
                };
                let solo = read(k, s, 0.).unwrap();
                assert!(read(s, k, 1.).is_none());
                for level in [0.35, 1.2] {
                    let mix = read(k + level * s, s + level * k, 1.).unwrap();
                    assert_eq!(mix.hits, 4);
                    for (i, slot) in mix.template.slots().iter().enumerate() {
                        assert_eq!(slot.is_some(), expected.contains(&i));
                        if let Some(step) = slot {
                            let reference = solo.template.slots()[i].unwrap();
                            assert!(step.offset.abs_diff(reference.offset) <= 3);
                            assert!(step.accent.abs_diff(reference.accent) <= 2);
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn a_hat_just_before_the_drum_does_not_steal_its_timing() {
        let mut mixed = pattern(48000, 1., 1., 0.);
        let hats = pattern(48000, 0., 0., 1.);
        for (i, x) in mixed.iter_mut().enumerate() {
            if let Some(h) = hats.get(i + 1152) {
                for c in 0..2 {
                    x[c] += h[c];
                }
            }
        }
        for (focus, step) in [(Focus::Kick, 3), (Focus::Snare, 1)] {
            let found = analyze(
                focus,
                "late",
                &mixed,
                48000,
                Meter::default(),
                120.,
                1,
                Grid::Eighth,
            )
            .unwrap();
            assert_eq!(found.hits, 4);
            assert!(found.template.slots()[step].unwrap().offset.abs_diff(80) <= 5);
        }
    }

    fn dark_hats(sr: usize) -> Vec<[f32; 2]> {
        let mut data = vec![[0.; 2]; sr * 2];
        for (step, chunk) in data.chunks_mut(sr / 8).enumerate() {
            for (i, sample) in chunk.iter_mut().enumerate() {
                let t = i as f32 / sr as f32;
                // Metallic inharmonic tail with a strong low resonance.
                let ring = (TAU * 792. * t).sin()
                    + 0.45 * (TAU * 6743. * t).sin()
                    + 0.35 * (TAU * 9137. * t).sin();
                let hat = ring * (-t * 72.).exp() * if step % 2 == 0 { 0.23 } else { 0.11 };
                *sample = [hat, hat * 0.7];
            }
        }
        data
    }

    #[test]
    fn dark_hats_do_not_become_snare_accents() {
        for sr in [44100, 48000, 96000] {
            let read = |input: &[[f32; 2]]| {
                analyze(
                    Focus::Snare,
                    "test",
                    input,
                    sr as u32,
                    Meter::default(),
                    120.,
                    1,
                    Grid::Sixteenth,
                )
            };
            let hats = dark_hats(sr);
            assert!(read(&hats).is_none());
            for snare in [0., 1.] {
                let mut mix = pattern(sr, 1., snare, 0.);
                for (frame, hat) in mix.iter_mut().zip(&hats) {
                    for ch in 0..2 {
                        frame[ch] += hat[ch];
                    }
                }
                let result = read(&mix);
                if snare == 0. {
                    assert!(result.is_none());
                } else {
                    let detected = result.unwrap();
                    assert_eq!(detected.hits, 4);
                    let reference = read(&pattern(sr, 0., 1., 0.)).unwrap();
                    for (step, expected) in detected
                        .template
                        .slots()
                        .iter()
                        .zip(reference.template.slots())
                    {
                        assert_eq!(step.is_some(), expected.is_some());
                        if let Some(step) = step {
                            assert!(step.accent.abs_diff(expected.unwrap().accent) <= 3);
                        }
                    }
                }
            }
        }
    }
}
