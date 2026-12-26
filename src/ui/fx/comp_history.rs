//! Rolling display of the rack's metered peaks and the compressor's own
//! gain reduction. One UI reader serves both the dock and detached windows.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

const STEP: Duration = Duration::from_millis(40);
const SLOTS: usize = 100;

#[derive(Default)]
pub(in crate::ui) struct History {
    pub show_history: Option<bool>,
    last: Option<Instant>,
    samples: VecDeque<[f32; 3]>,
}

fn level(peak: [f32; 2]) -> f32 {
    let peak = peak[0].max(peak[1]);
    if !peak.is_finite() || peak < 0.001 {
        return 0.;
    }
    (1. + peak.log10() / 3.).clamp(0., 1.)
}

impl History {
    pub(super) fn record(&mut self, now: Instant, input: [f32; 2], output: [f32; 2], gr: f32) {
        let (i, o) = (level(input), level(output));
        let reduction = if gr.is_finite() && (i > 0. || o > 0.) {
            (gr.abs() / 24.).min(1.)
        } else {
            0.
        };
        let sample = [i, o, reduction];
        let steps = self.last.map_or(1, |last| {
            (now.saturating_duration_since(last).as_millis() / STEP.as_millis()).min(SLOTS as u128)
                as usize
        });
        if steps == 0 {
            if let Some(bin) = self.samples.back_mut() {
                for (peak, value) in bin.iter_mut().zip(sample) {
                    *peak = peak.max(value);
                }
            }
            return;
        }
        // Preserve elapsed time across uneven UI refreshes. Never stretch a
        // stale meter value across a window hidden for several seconds.
        self.last = Some(match self.last {
            Some(last) if steps < SLOTS => last + STEP * steps as u32,
            _ => now,
        });
        // A skipped UI update is not silence. Join nearby snapshots in
        // display space, but start a new trace after a long interruption.
        if steps > 12 {
            self.samples.clear();
        } else if let Some(&previous) = self.samples.back() {
            for i in 1..steps {
                let t = i as f32 / steps as f32;
                self.push(std::array::from_fn(|k| {
                    previous[k] + (sample[k] - previous[k]) * t
                }));
            }
        }
        self.push(sample);
    }

    fn push(&mut self, sample: [f32; 3]) {
        if self.samples.len() == SLOTS {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub(in crate::ui) fn points(&self, channel: usize) -> Vec<(f32, f32)> {
        let start = SLOTS - self.samples.len();
        self.samples
            .iter()
            .enumerate()
            .map(|(i, sample)| {
                let x = (start + i) as f32 / (SLOTS - 1) as f32;
                let y = if channel == 2 {
                    1. - sample[2] / 3.
                } else {
                    sample[channel] * (2. / 3.)
                };
                (x, y)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn irregular_ui_frames_do_not_draw_silence_over_a_held_note() {
        let mut h = History::default();
        let t = Instant::now();
        for i in [0, 1, 3, 6, 7, 12] {
            h.record(t + i * STEP, [0.5; 2], [0.25; 2], 6.);
        }
        assert_eq!(h.samples.len(), 13);
        assert!(h.samples.iter().all(|s| *s == h.samples[0]));
        h.record(t + 30 * STEP, [0.25; 2], [0.25; 2], 0.);
        assert_eq!(h.samples.len(), 1);
    }

    #[test]
    fn meter_time_tracks_elapsed_time_not_view_refresh_count() {
        let mut history = History::default();
        let t = Instant::now();
        history.record(t, [0., 1.], [0.1; 2], 12.);
        history.record(t + STEP / 2, [0.; 2], [0.; 2], 0.);
        assert_eq!(history.samples.len(), 1);
        assert_eq!(history.samples[0][0], 1.);
        assert_eq!(history.samples[0][2], 0.5);
        history.record(t + 3 * STEP, [0.; 2], [0.; 2], 6.);
        assert_eq!(history.samples.len(), 4);
        assert_eq!(history.samples[3], [0.; 3]);
        for i in 4..180 {
            history.record(t + i * STEP, [0.5; 2], [0.4; 2], 3.);
        }
        assert_eq!(history.samples.len(), SLOTS);
        history.record(
            t + Duration::from_secs(15),
            [f32::INFINITY; 2],
            [0.; 2],
            f32::NAN,
        );
        assert_eq!(history.samples.len(), 1);
        assert_eq!(history.samples[0], [0.; 3]);
    }
}
