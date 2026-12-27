//! A device callback can span several 256-frame mixer chunks. Measure the
//! complete callback, including any work scheduled for the next one.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Deadlines {
    smoothed: AtomicU32,
    peak: AtomicU32,
    late: AtomicU32,
    blocks: AtomicU32,
    frames: AtomicU32,
}

pub(super) struct Budget {
    frames: usize,
    seconds: f64,
}

impl Budget {
    pub(super) fn new(frames: usize, rate: u32) -> Self {
        Self {
            frames,
            seconds: frames as f64 / f64::from(rate.max(1)),
        }
    }

    // A zero-length request cancels the previous batch without copying a
    // checkpoint. Never skip audio, MIDI or effects to meet a deadline.
    pub(super) fn lookahead(&self, elapsed: Duration) -> usize {
        if elapsed.as_secs_f64() < self.seconds {
            self.frames
        } else {
            0
        }
    }
}

impl Deadlines {
    pub(super) fn record(&self, budget: Budget, elapsed: Duration) {
        if budget.frames == 0 {
            return;
        }
        let secs = elapsed.as_secs_f64();
        let pct = (100. * secs / budget.seconds) as f32;
        let prev = self.load();
        let smooth = if prev <= 0. {
            pct
        } else {
            prev * 0.85 + pct * 0.15
        };
        self.smoothed
            .store(smooth.clamp(0., 999.).to_bits(), Relaxed);
        self.frames.store(budget.frames as u32, Relaxed);
        self.blocks.fetch_add(1, Relaxed);
        if pct > self.peak() {
            self.peak.store(pct.to_bits(), Relaxed);
        }
        if secs > budget.seconds {
            self.late.fetch_add(1, Relaxed);
        }
    }

    pub(super) fn load(&self) -> f32 {
        f32::from_bits(self.smoothed.load(Relaxed))
    }
    pub(super) fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Relaxed))
    }
    pub(super) fn frames(&self) -> u32 {
        self.frames.load(Relaxed)
    }
    pub(super) fn late(&self) -> u32 {
        self.late.load(Relaxed)
    }
    pub(super) fn blocks(&self) -> u32 {
        self.blocks.load(Relaxed)
    }
    pub(super) fn reset(&self) {
        self.peak.store(0, Relaxed);
        self.blocks.store(0, Relaxed);
        self.late.store(0, Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_overrun_is_visible_even_when_the_average_is_low() {
        let d = Deadlines::default();
        for ms in [2, 6] {
            d.record(Budget::new(256, 48000), Duration::from_millis(ms));
        }
        assert!(d.load() < 60.);
        assert_eq!(d.peak(), 112.5);
        assert_eq!((d.late(), d.blocks(), d.frames()), (1, 2, 256));
        let smooth = d.load();
        d.reset();
        assert_eq!((d.late(), d.blocks(), d.peak()), (0, 0, 0.));
        assert_eq!(d.load(), smooth);
        d.record(Budget::new(0, 48000), Duration::from_secs(1));
        assert_eq!(d.blocks(), 0);
    }

    #[test]
    fn speculative_work_must_fit_in_this_device_period() {
        let d = Deadlines::default();
        for frames in [128, 256, 512, 1024] {
            let b = Budget::new(frames, 32000);
            let period = Duration::from_micros((frames * 1000 / 32) as u64);
            assert_eq!(b.lookahead(period / 2), frames);
            assert_eq!(b.lookahead(period), 0);
            assert_eq!(b.lookahead(period + Duration::from_nanos(1)), 0);
            d.record(b, period);
        }
        assert_eq!((d.late(), d.blocks(), d.peak()), (0, 4, 100.));
    }
}
