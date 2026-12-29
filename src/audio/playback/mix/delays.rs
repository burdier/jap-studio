//! Prepare delay lines away from the mixer callback and align offline stems.
use super::{DelayLine, MasterDelays, Mix, Stem, compensation};
use std::sync::Arc;

impl MasterDelays {
    pub fn prepare(
        latencies: &[u64],
        parents: &[Option<usize>],
        previous: Option<&Self>,
        previous_index: impl Fn(usize) -> Option<usize>,
    ) -> Result<Self, String> {
        let (longest, input, output) = compensation(latencies, parents);
        if input
            .iter()
            .chain(&output)
            .copied()
            .sum::<u64>()
            .saturating_add(longest)
            > 16 * 1024 * 1024
        {
            return Err("Cross-track latency compensation exceeds available delay memory".into());
        }
        let lines = |latencies: Vec<u64>, previous: Option<&[DelayLine]>| -> Vec<DelayLine> {
            latencies
                .into_iter()
                .enumerate()
                .map(|(i, samples)| {
                    let line = previous
                        .and_then(|old| old.get(previous_index(i)?))
                        .filter(|(n, _)| *n == samples)
                        .map(|(_, line)| line.clone())
                        .unwrap_or_else(|| {
                            Arc::new(crate::audio::effects::CompensationDelay::new(
                                samples as usize,
                            ))
                        });
                    (samples, line)
                })
                .collect()
        };
        let drums = previous
            .filter(|p| p.longest == longest)
            .map(|p| p.drums.clone())
            .unwrap_or_else(|| {
                (
                    longest,
                    Arc::new(crate::audio::effects::CompensationDelay::new(
                        longest as usize,
                    )),
                )
            });
        Ok(Self {
            longest,
            drums,
            input: lines(input, previous.map(|p| p.input.as_slice())),
            output: lines(output, previous.map(|p| p.output.as_slice())),
        })
    }
}

impl Mix {
    pub(crate) fn output_latency(&self) -> u64 {
        self.score.latency
    }

    // A child tap precedes its parent's rack and final compensation.
    // Drum taps are captured before the drum bus is aligned to the mix.
    pub(crate) fn stem_wait(&self, stem: Stem) -> u64 {
        match stem {
            Stem::Drum(_) => self.output_latency(),
            Stem::Track(id) => self
                .tracks
                .iter()
                .find(|t| t.control.id == id)
                .and_then(|t| t.control.parent)
                .map_or(0, |p| {
                    self.delays.read(|d| d.longest.saturating_sub(d.input[p].0))
                }),
        }
    }
}
