//! Monophonic pitch estimation on the analyzer consumer, never the render thread.
use super::tap::Samples;
use rtrb::Consumer;

#[derive(Default)]
pub(crate) struct Tuner {
    rate: u32,
    history: Vec<[f32; 2]>,
    idle: u8,
}

impl Tuner {
    pub fn poll(&mut self, input: &mut Consumer<Samples>) -> Option<f64> {
        let available = input.slots();
        if available == 0 {
            self.idle = self.idle.saturating_add(1);
            if self.idle < 3 {
                return None;
            }
            self.history.clear();
            return Some(0.);
        }
        self.idle = 0;
        for _ in 0..available {
            let Ok(block) = input.pop() else { break };
            if block.rate != self.rate {
                self.history.clear();
                self.rate = block.rate;
            }
            self.history.extend_from_slice(&block.frames[..block.len]);
        }
        let window = self.rate as usize / 12;
        if window < 512 || self.history.len() < window {
            return Some(0.);
        }
        self.history.drain(..self.history.len() - window);
        Some(detect(&self.history, self.rate))
    }
}

fn detect(frames: &[[f32; 2]], rate: u32) -> f64 {
    // Use the stronger channel so inverted stereo or a hard pan doesn't mute the input.
    let power = |ch: usize| frames.iter().map(|s| s[ch] * s[ch]).sum::<f32>();
    let ch = usize::from(power(1) > power(0));
    let stride = (rate as usize / 12000).max(1);
    let fs = rate as f64 / stride as f64;
    let samples: Vec<f64> = frames
        .chunks_exact(stride)
        .map(|c| c.iter().map(|s| s[ch] as f64).sum::<f64>() / stride as f64)
        .collect();
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    if samples.iter().map(|x| (x - mean).powi(2)).sum::<f64>() < 1e-7 * samples.len() as f64 {
        return 0.;
    }
    // YIN cumulative mean normalized difference, first convincing minimum.
    let max = (fs / 30.).ceil() as usize;
    let min = (fs / 1600.).floor() as usize;
    let mut sum = 0.;
    let (mut prev, mut mid) = (1., 1.);
    for lag in 1..=max + 1 {
        let diff = samples[..samples.len() - max - 1]
            .iter()
            .zip(&samples[lag..])
            .map(|(x, y)| (x - y).powi(2))
            .sum::<f64>();
        sum += diff;
        let next = diff * lag as f64 / sum.max(f64::EPSILON);
        if lag > min && mid < 0.14 && mid < prev && mid <= next {
            let offset = 0.5 * (prev - next) / (prev - 2. * mid + next);
            return fs / ((lag - 1) as f64 + offset);
        }
        (prev, mid) = (mid, next);
    }
    0.
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{analyzer::tap::Tap, effects::Plan};
    #[test]
    fn tuner_reads_track_without_changing_samples_and_clears_on_stop() {
        let (tap, mut input) = Tap::new();
        tap.activate(true);
        let plan = Plan::Analyzer(tap);
        let mut tuner = Tuner::default();
        for (rate, hz) in [
            (44100, 82.407),
            (48000, 440.),
            (96000, 445.),
            (48000, 32.703),
        ] {
            let mut audio: Vec<_> = (0..rate / 10)
                .map(|i| {
                    let phase = std::f64::consts::TAU * i as f64 * hz / rate as f64;
                    let x = (0.4 * phase.sin() + 0.12 * (2. * phase).sin()) as f32;
                    [x, -x]
                })
                .collect();
            let original = audio.clone();
            plan.process(&mut audio, rate);
            assert_eq!(original, audio);
            let measured = tuner.poll(&mut input).unwrap();
            assert!(
                (1200. * (measured / hz).log2()).abs() < 2.,
                "{measured} vs {hz}"
            );
        }
        assert_eq!(tuner.poll(&mut input), None);
        tuner.poll(&mut input);
        assert_eq!(tuner.poll(&mut input), Some(0.));
        assert_eq!(detect(&[[0.01; 2]; 4000], 48000), 0.);
    }
}
