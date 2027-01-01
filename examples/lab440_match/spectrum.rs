//! Relative energy on each side of the attack. Stereo power avoids mono
//! cancellation. Quiet tails should not outweigh the audible part of a note.
use realfft::RealFftPlanner;

const N: usize = 2048;
pub type Frame = [f32; 2];
#[derive(Debug, Clone, Copy)]
pub struct Profile {
    pub bands: [f32; 6],
    pub onset: f32,
    pub held: f32,
    pub contour: f32,
    pub peak: f32,
    pub rms: f32,
}
fn db(power: f32) -> f32 {
    10. * power.max(1e-12).log10()
}

pub fn band(hz: usize) -> usize {
    match hz {
        0..150 => 0,
        150..530 => 1,
        530..1300 => 2,
        1300..3000 => 3,
        3000..6000 => 4,
        _ => 5,
    }
}

pub struct Analyzer {
    fft: std::sync::Arc<dyn realfft::RealToComplex<f32>>,
    window: Vec<f32>,
}

impl Analyzer {
    pub fn new() -> Self {
        Self {
            fft: RealFftPlanner::new().plan_fft_forward(N),
            window: (0..N)
                .map(|j| (std::f32::consts::PI * j as f32 / N as f32).sin().powi(2))
                .collect(),
        }
    }
    pub fn power(&self, samples: &[Frame]) -> Vec<f32> {
        let mut result = vec![0.; N / 2 + 1];
        self.each_window(samples, |_, out| {
            for (x, c) in result.iter_mut().zip(out) {
                *x += c.norm_sqr();
            }
        });
        result
    }
    fn each_window(
        &self,
        samples: &[Frame],
        mut observe: impl FnMut(usize, &[realfft::num_complex::Complex32]),
    ) {
        let mut input = self.fft.make_input_vec();
        let mut out = self.fft.make_output_vec();
        let mut scratch = self.fft.make_scratch_vec();

        for (start, window) in samples.windows(N).enumerate().step_by(1024) {
            let phase = usize::from(start + N / 2 >= 4800);

            for side in 0..2 {
                for ((x, frame), w) in input.iter_mut().zip(window).zip(&self.window) {
                    *x = frame[side] * w;
                }
                self.fft
                    .process_with_scratch(&mut input, &mut out, &mut scratch)
                    .unwrap();
                observe(phase, &out);
            }
        }
    }
    pub fn measure(&self, samples: &[Frame]) -> Profile {
        let mut energy = [[0.; 6]; 2];
        let mut counts = [0.; 2];
        self.each_window(samples, |phase, out| {
            counts[phase] += 1.;
            for (j, c) in out.iter().enumerate().skip(1) {
                let hz = j * 48000 / N;
                if hz >= 12000 {
                    break;
                }
                let band = band(hz);
                energy[phase][band] += c.norm_sqr();
            }
        });
        let sum = |x: [f32; 6]| x.into_iter().sum::<f32>().max(1e-15);
        let presence = |e: [f32; 6]| db((e[3] + e[4]) / sum(e)).max(-42.);
        let [a, b] = energy;
        let total = sum(a) + sum(b);
        let bands = std::array::from_fn(|j| ((a[j] + b[j]) / total).max(0.));
        let peak = samples.iter().flatten().fold(0f32, |p, x| p.max(x.abs()));
        Profile {
            bands,
            onset: presence(a),
            held: presence(b),
            contour: (db(sum(b) / counts[1]) - db(sum(a) / counts[0])).clamp(-35., 35.),
            peak,
            rms: db(
                samples.iter().flatten().map(|x| x * x).sum::<f32>() / (2 * samples.len()) as f32
            ),
        }
    }
}
impl Profile {
    pub fn presence(self) -> f32 {
        db(self.bands[3] + self.bands[4]).max(-42.)
    }
    pub fn body(self) -> f32 {
        db(self.bands[1] + self.bands[2]).max(-28.)
    }
    pub fn cost(self, target: Self) -> f32 {
        // Log error for quieter details and linear energy shares to guard
        // the fundamental. Neither output gain nor peak enters the target.
        let mut cost = 1.6 * (self.presence() - target.presence()).abs()
            + 0.9 * (self.body() - target.body()).abs()
            + 0.35 * (self.contour - target.contour).abs();
        for (j, (x, y)) in self.bands.into_iter().zip(target.bands).enumerate() {
            cost += 4. * (x.sqrt() - y.sqrt()).abs()
                + [0.08, 0.12, 0.26, 0.24, 0.3, 0.19][j]
                    * (db(x).max(-40.) - db(y).max(-40.)).abs();
        }
        if target.contour < 14. {
            cost += 0.37 * (self.onset - target.onset).abs();
        }
        if target.contour > -18. {
            cost += 0.48 * (self.held - target.held).abs();
        }
        cost
    }
    pub fn needs_work(self, target: Self) -> bool {
        self.rms > -85.
            && target.rms > -70.
            && (target.presence() - self.presence() > 2.
                || (target.body() - self.body() > 2.5 && target.body() > -16.)
                || (target.onset - self.onset > 5. && target.contour < 8.)
                || (target.held - self.held > 5. && target.contour > -12.))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn matching_is_level_invariant_and_distinguishes_a_dark_sustain() {
        let analyzer = Analyzer::new();
        let note = |gain: f32, held: f32| {
            (0..24000)
                .map(|i| {
                    let t = std::f32::consts::TAU * i as f32 / 48000.;
                    let x = gain
                        * ((220. * t).sin()
                            + if i < 4800 { 0.2 } else { held } * (2200. * t).sin());
                    [x, -x]
                })
                .collect::<Vec<_>>()
        };
        let reference = analyzer.measure(&note(0.4, 0.2));
        let quiet = analyzer.measure(&note(0.02, 0.2));
        let dark = analyzer.measure(&note(0.4, 0.01));
        assert!(quiet.cost(reference) < 0.01);
        assert!(!quiet.needs_work(reference));
        assert!(dark.needs_work(reference) && dark.cost(reference) > 20.);
    }
}
