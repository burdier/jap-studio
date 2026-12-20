//! A reading of a piano performance. Only written notes are regrouped here.
use super::{PPQ, Pattern, WrittenNote};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piano {
    pub split: u8,
    pub fifths: i8,
    pub simplify: bool,
    pub legato: bool,
    pub(crate) pulse: i64,
}

impl Piano {
    /// Estimate once on entering Piano mode, so an edit cannot move the grid under the pointer.
    pub fn analyze(pattern: &Pattern) -> Self {
        let notes = pattern.notes();
        let mut histogram = [0i64; 12];
        let mut cuts = [0i64; 9];
        for (i, n) in notes.iter().enumerate() {
            histogram[usize::from(n.pitch % 12)] += 1;
            // Prefer keeping small intervals struck together in the same hand.
            for other in notes[..i]
                .iter()
                .rev()
                .take(16)
                .take_while(|p| n.start.0 - p.start.0 < PPQ / 10)
            {
                if n.pitch.abs_diff(other.pitch) > 7 {
                    continue;
                }
                for (j, cost) in cuts.iter_mut().enumerate() {
                    if (other.pitch < 56 + j as u8) != (n.pitch < 56 + j as u8) {
                        *cost += 1;
                    }
                }
            }
        }
        let split = (56u8..=64)
            .min_by_key(|p| {
                cuts[usize::from(*p - 56)] * 8
                    + i64::from(p.abs_diff(60)) * (notes.len() as i64 / 8 + 1)
            })
            .unwrap_or(60);
        let fifths = (-5i8..=5)
            .min_by_key(|k| {
                let in_scale: i64 = [0, 2, 4, 5, 7, 9, 11]
                    .iter()
                    .map(|&step| histogram[(step + *k * 7).rem_euclid(12) as usize])
                    .sum();
                (notes.len() as i64 - in_scale) * 4 + i64::from(k.abs())
            })
            .unwrap_or(0);

        // Some audio transcribers stamp 120 BPM onto a performance at another tempo.
        // Require a clear, sustained improvement over the source grid before compensating.
        let sample = &notes[..notes.len().min(512)];
        let error = |pulse: i64| -> f64 {
            sample
                .iter()
                .map(|n| {
                    let phase = (n.start.0 % pulse) as f64 * 2. / pulse as f64;
                    (phase - phase.round()).powi(2)
                })
                .sum()
        };
        let mut pulse = PPQ;
        if sample.len() >= 16 {
            let nominal = error(PPQ);
            let mut best = nominal;
            for candidate in PPQ * 9 / 10..=PPQ * 11 / 10 {
                let cost = error(candidate);
                if cost < best && cost < nominal * 0.4 && cost < 0.03 * sample.len() as f64 {
                    pulse = candidate;
                    best = cost;
                }
            }
        }
        Self {
            split,
            fifths,
            simplify: true,
            legato: true,
            pulse,
        }
    }

    pub fn pulse(self) -> i64 {
        if self.simplify { self.pulse } else { PPQ }
    }

    pub fn written(self, tick: i64) -> i64 {
        ((i128::from(tick) * i128::from(PPQ) + i128::from(self.pulse() / 2))
            / i128::from(self.pulse())) as i64
    }

    pub fn source(self, tick: i64) -> i64 {
        ((i128::from(tick) * i128::from(self.pulse()) + i128::from(PPQ / 2)) / i128::from(PPQ))
            as i64
    }

    pub(super) fn key(self) -> &'static str {
        [
            "des", "aes", "ees", "bes", "f", "c", "g", "d", "a", "e", "b",
        ][(self.fifths.clamp(-5, 5) + 5) as usize]
    }

    /// In each hand give simultaneous attacks one written duration. Cut pedal tails
    /// at the next attack without touching source durations, velocities or IDs.
    pub(super) fn group(self, notes: &mut [WrittenNote], bar: i64) {
        notes.sort_by_key(|n| (n.pitch < self.split, n.start));
        let mut bass = Vec::new();
        if self.legato {
            bass.extend(
                notes
                    .iter()
                    .filter(|n| n.pitch < self.split)
                    .map(|n| n.start),
            );
            bass.dedup();
        }
        let mut next = [i64::MAX; 2];
        for chord in notes
            .chunk_by_mut(|a, b| {
                a.start == b.start && (a.pitch < self.split) == (b.pitch < self.split)
            })
            .rev()
        {
            let hand = usize::from(chord[0].pitch < self.split);
            let start = chord[0].start;
            let end = chord.iter().map(|n| n.end).max().unwrap().min(next[hand]);
            let gap = next[hand] - end;
            // Only fill a long rest if an independent accompaniment keeps the
            // pulse going under a single melody note. Never infer a new attack.
            let sustain = self.legato
                && hand == 0
                && chord.len() == 1
                && chord[0].articulation != super::Articulation::Staccato
                && next[hand] - start <= 2 * bar
                && next[hand] - start <= 8 * PPQ
                && end - start >= PPQ / 2
                && accompaniment_continues(&bass, start, next[hand]);
            for n in chord {
                n.end = if gap <= PPQ / 2 || sustain {
                    next[hand]
                } else {
                    end
                };
            }
            next[hand] = start;
        }
    }
}

fn accompaniment_continues(bass: &[i64], start: i64, end: i64) -> bool {
    let pulses = &bass[bass.partition_point(|&t| t < start)..bass.partition_point(|&t| t < end)];
    let tolerance = PPQ * 3 / 2;
    pulses.len() >= 2
        && pulses[0] - start <= tolerance
        && end - pulses[pulses.len() - 1] <= tolerance
        && pulses.windows(2).all(|pair| pair[1] - pair[0] <= tolerance)
}
