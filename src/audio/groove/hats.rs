//! Offline hi-hat focus. A repeated sample has a recognizable high-frequency
//! waveform even when its onset coincides with a much louder drum.
use realfft::RealFftPlanner;
use std::f32::consts::{FRAC_1_SQRT_2, PI};

struct HighPass {
    b: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 2],
    z2: [f32; 2],
}
impl HighPass {
    fn new(rate: u32, cutoff: f32) -> Self {
        let k = (PI * cutoff / rate as f32).tan();
        let d = k / FRAC_1_SQRT_2;
        let b = 1. / (1. + d + k * k);
        Self {
            b,
            a1: 2. * (k * k - 1.) * b,
            a2: (1. - d + k * k) * b,
            z1: [0.; 2],
            z2: [0.; 2],
        }
    }
    fn run(&mut self, x: f32, c: usize) -> f32 {
        let v = x * self.b;
        let y = v + self.z1[c];
        self.z1[c] = self.z2[c] - 2. * v - self.a1 * y;
        self.z2[c] = v - self.a2 * y;
        y
    }
}

#[derive(Default, Clone, Copy)]
struct Energy {
    total: f32,
    high: [f32; 2],
    body: f32,
}
impl Energy {
    fn treble(&self) -> f32 {
        self.high[0] + self.high[1]
    }
}
struct Candidate {
    start: usize,
    level: f32,
    clarity: f32,
    channel: usize,
}

/// Compare 24 ms bursts against their preceding floor. A bright click on
/// a low drum alone does not qualify as a clean reference.
fn candidates(levels: &[Energy]) -> Vec<Candidate> {
    let peak = levels.iter().map(Energy::treble).fold(0f32, f32::max);
    let mut out = Vec::new();
    let mut i = 0;
    while i < levels.len() {
        let before = &levels[i.saturating_sub(18)..i];
        let after = &levels[i..(i + 6).min(levels.len())];
        let prev = before.iter().map(Energy::treble).fold(0f32, f32::max);
        let next = after.iter().map(Energy::treble).fold(0f32, f32::max);
        if next < peak * 0.0005 || next <= prev * 3. {
            i += 1;
            continue;
        }
        let start = i + after
            .iter()
            .position(|v| v.treble() >= (prev * 1.5).max(next * 0.02))
            .unwrap_or(0);
        let mut e = Energy::default();
        for v in &levels[start..(start + 24).min(levels.len())] {
            e.total += v.total;
            e.body += v.body;
            for ch in 0..2 {
                e.high[ch] += v.high[ch];
            }
        }
        if e.total > 0. && e.treble() > 0. {
            let high = e.treble() / e.total;
            let bright = e.body / e.total;
            if (high > 0.26 && bright > 0.56) || (high > 0.18 && bright > 0.8) {
                out.push(Candidate {
                    start,
                    level: e.treble().sqrt(),
                    clarity: high + 0.4 * bright,
                    channel: usize::from(e.high[1] > e.high[0]),
                });
            }
        }
        i = start + 31;
    }
    out
}

pub(super) fn detect(input: &[[f32; 2]], rate: u32) -> Vec<(usize, f32)> {
    if rate < 12_000 || input.is_empty() {
        return vec![];
    }
    let hop = (rate as f32 / 1000.).round() as usize;
    let cutoff = 4800f32.min(rate as f32 * 0.32);
    let mut hp = HighPass::new(rate, cutoff);
    let mut hp2 = HighPass::new(rate, cutoff);
    let mut body = HighPass::new(rate, 1200.);
    let mut body2 = HighPass::new(rate, 1200.);
    let mut levels = Vec::with_capacity(input.len().div_ceil(hop));
    let mut filtered = Vec::with_capacity(input.len() + hop * 2);
    filtered.resize(hop * 2, [0.; 2]);
    for chunk in input.chunks(hop) {
        let mut energy = Energy::default();
        for frame in chunk {
            let mut h = [0.; 2];
            for ch in 0..2 {
                let x = frame[ch];
                h[ch] = hp2.run(hp.run(x, ch), ch);
                let bright = body2.run(body.run(x, ch), ch);
                energy.total += x * x;
                energy.high[ch] += h[ch] * h[ch];
                energy.body += bright * bright;
            }
            filtered.push(h);
        }
        levels.push(energy);
    }
    let clear = candidates(&levels);
    let Some(seed) = clear.iter().max_by(|a, b| a.clarity.total_cmp(&b.clarity)) else {
        return vec![];
    };
    if seed.level < 1e-5 {
        return vec![];
    }
    let channel = seed.channel;
    let start = (seed.start + 2) * hop;
    let len = (32 * hop).min(filtered.len() - start);
    let matched = if len >= 12 * hop {
        match_sample(&filtered, channel, start, len, hop, &levels)
    } else {
        vec![]
    };
    if matched.len() >= 2 && matched.len() * 2 >= clear.len() {
        return matched;
    }
    // Varying acoustic articulations may not repeat a waveform. Only use
    // bright, unobscured attacks in this case. Never fall back to the full kit.
    clear
        .into_iter()
        .filter(|v| v.clarity >= 0.75)
        .map(|v| (v.start * hop, v.level))
        .collect()
}

/// Overlap-save correlation. Projection onto the reference gives an estimate
/// of hat amplitude independent of the overall level of the mixed attack.
fn match_sample(
    input: &[[f32; 2]],
    ch: usize,
    start: usize,
    len: usize,
    hop: usize,
    levels: &[Energy],
) -> Vec<(usize, f32)> {
    let size = (len * 2).next_power_of_two();
    let stride = size - len + 1;
    let mut planner = RealFftPlanner::<f32>::new();
    let forward = planner.plan_fft_forward(size);
    let inverse = planner.plan_fft_inverse(size);
    let mut time = forward.make_input_vec();
    let mut scratch =
        vec![Default::default(); forward.get_scratch_len().max(inverse.get_scratch_len())];
    for (v, s) in time.iter_mut().zip(&input[start..start + len]) {
        *v = s[ch];
    }
    let norm = time.iter().map(|v| v * v).sum::<f32>().sqrt();
    if norm <= 1e-6 {
        return vec![];
    }
    let mut reference = forward.make_output_vec();
    if forward
        .process_with_scratch(&mut time, &mut reference, &mut scratch)
        .is_err()
    {
        return vec![];
    }
    for v in &mut reference {
        *v = v.conj() / (size as f32 * norm);
    }
    let mut spectrum = forward.make_output_vec();
    let mut found = Vec::<(usize, f32)>::new();

    let mut power = input[..len]
        .iter()
        .map(|v| f64::from(v[ch]).powi(2))
        .sum::<f64>();
    for base in (0..input.len()).step_by(stride) {
        time.fill(0.);
        for (v, s) in time.iter_mut().zip(&input[base..]) {
            *v = s[ch];
        }
        if forward
            .process_with_scratch(&mut time, &mut spectrum, &mut scratch)
            .is_err()
        {
            return vec![];
        }
        for (v, r) in spectrum.iter_mut().zip(&reference) {
            *v *= r;
        }
        if inverse
            .process_with_scratch(&mut spectrum, &mut time, &mut scratch)
            .is_err()
        {
            return vec![];
        }
        for (j, &level) in time[..stride.min(input.len() - base)].iter().enumerate() {
            let frame = base + j;
            let pos = frame.saturating_sub(hop * 2);
            let strong = level > norm * 0.06 && level > 0.16 * (power.max(0.) as f32).sqrt();
            if strong && attack_near(levels, pos / hop) {
                if let Some(last) = found.last_mut().filter(|(p, _)| pos - *p < hop * 32) {
                    if level > last.1 {
                        *last = (pos, level);
                    }
                } else {
                    found.push((pos, level));
                }
            }
            power -= f64::from(input[frame][ch]).powi(2);
            if let Some(v) = input.get(frame + len) {
                power += f64::from(v[ch]).powi(2);
            }
        }
    }
    found
}

fn attack_near(levels: &[Energy], tick: usize) -> bool {
    let prev = levels[tick.saturating_sub(13)..tick.saturating_sub(3)]
        .iter()
        .map(Energy::treble)
        .sum::<f32>()
        / 10.;
    let now = levels[tick.saturating_sub(2)..(tick + 7).min(levels.len())]
        .iter()
        .map(Energy::treble)
        .sum::<f32>()
        / 9.;
    let earlier = levels[tick.saturating_sub(30)..tick.saturating_sub(20)]
        .iter()
        .map(Energy::treble)
        .sum::<f32>()
        / 10.;
    now > prev * 1.6 || (tick >= 30 && now > earlier * 2.5)
}

#[cfg(test)]
mod tests {
    use super::super::{Focus, analyze};
    use elevate::musical::{groove::Grid, time::Meter};
    use std::f32::consts::TAU;

    fn loop_frames(rate: usize, hats: f32, drums: f32) -> Vec<[f32; 2]> {
        let mut data = vec![[0.; 2]; rate * 2];
        for beat in 0..4 {
            for (i, frame) in data[beat * rate / 2..][..rate / 2].iter_mut().enumerate() {
                let t = i as f32 / rate as f32;
                let kick = (TAU * 70. * t).sin() * (-t * 18.).exp();
                let snare =
                    ((TAU * 210. * t).sin() + 0.23 * (TAU * 5100. * t).sin()) * (-t * 34.).exp();
                let drum = if beat % 2 == 0 { kick } else { snare };
                let mut hat = 0.;
                for (start, volume) in [(0, 0.15), (rate / 3, 0.08)] {
                    if i >= start {
                        let q = (i - start) as f32 / rate as f32;
                        hat += volume
                            * ((TAU * 7222. * q).sin() + (TAU * 10913. * q).sin())
                            * (-q * 88.).exp();
                    }
                }
                *frame = [drum * drums + hat * hats, drum * drums - hat * hats];
            }
        }
        data
    }

    #[test]
    fn hat_groove_tracks_swing_and_dynamics_with_louder_drums() {
        for rate in [44100, 48000, 96000] {
            let extract = |d| {
                analyze(
                    Focus::Hats,
                    "hats",
                    &loop_frames(rate, 1., d),
                    rate as u32,
                    Meter::default(),
                    120.,
                    1,
                    Grid::Auto,
                )
                .unwrap()
            };
            let solo = extract(0.);
            for level in [0.12, 0.65] {
                let mix = extract(level);
                assert_eq!(mix.hits, 8);
                assert_eq!(mix.template.swing(), Some(67));
                assert_eq!(mix.template.slots().len(), 8);
                for (a, b) in solo.template.slots().iter().zip(mix.template.slots()) {
                    assert!(a.unwrap().offset.abs_diff(b.unwrap().offset) <= 3);
                    assert!(a.unwrap().accent.abs_diff(b.unwrap().accent) <= 2);
                }
                assert!(mix.template.slots()[0].unwrap().accent > 3);
                assert!(mix.template.slots()[1].unwrap().accent < -3);
            }
        }
    }

    #[test]
    fn no_hat_means_no_template_instead_of_a_full_kit_fallback() {
        for data in [vec![[0.; 2]; 96000], loop_frames(48000, 0., 0.8)] {
            assert!(
                analyze(
                    Focus::Hats,
                    "hats",
                    &data,
                    48000,
                    Meter::default(),
                    120.,
                    1,
                    Grid::Auto
                )
                .is_none()
            );
        }
    }
}
