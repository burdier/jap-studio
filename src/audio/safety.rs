//! Last line of defence for Jap's live outputs. No project state, no effect on
//! exports, no locks, allocation, timers or UI calls on an audio thread.
use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

// Peak above +18 dBFS, or a signal pinned to the rails for 512 frames.
// This is a fault detector, not a loudness limiter or an SPL measurement.
const RUNAWAY: f32 = 8.0;
const RAIL: f32 = 0.999;
const MAX_RAIL: u16 = 512;
pub(crate) static MONITORS: Cutout = Cutout::new();

pub(crate) struct Cutout(AtomicU32);
#[derive(Clone, Copy)]
pub(crate) struct Incident(u32);

thread_local! {
    // The audio thread owns its history across the DAW's 256-frame chunks.
    static HISTORY: Cell<(u32, u16)> = const { Cell::new((0, 0)) };
}

impl Cutout {
    pub(super) const fn new() -> Self {
        Self(AtomicU32::new(0))
    }

    pub(crate) fn incident(&self) -> Option<Incident> {
        let epoch = self.0.load(Ordering::Acquire);
        (epoch & 1 != 0).then_some(Incident(epoch))
    }

    // A delayed click from an old banner cannot clear a newer incident.
    pub(crate) fn rearm(&self, incident: Incident) {
        let _ = self.0.compare_exchange(
            incident.0,
            incident.0.wrapping_add(1),
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    pub(super) fn block(&self, frames: &[[f32; 2]]) -> bool {
        let epoch = self.0.load(Ordering::Acquire);
        if epoch & 1 != 0 {
            return true;
        }
        HISTORY.with(|history| self.inspect(epoch, frames, history))
    }

    fn inspect(&self, epoch: u32, frames: &[[f32; 2]], history: &Cell<(u32, u16)>) -> bool {
        let (previous, mut run) = history.get();
        if previous != epoch {
            run = 0;
        }
        for &[l, r] in frames {
            let peak = l.abs().max(r.abs());
            run = if peak >= RAIL { run + 1 } else { 0 };
            if !l.is_finite() || !r.is_finite() || peak >= RUNAWAY || run >= MAX_RAIL {
                self.0.fetch_or(1, Ordering::AcqRel);
                return true;
            }
        }
        history.set((epoch, run));
        self.0.load(Ordering::Acquire) != epoch
    }
}

// Check the raw sum before the metronome's existing clamp can hide a runaway.
#[inline]
pub(super) fn click_sum(sample: f32, click: f32) -> f32 {
    let sum = sample + click;
    if !sum.is_finite() || sum.abs() >= RUNAWAY {
        MONITORS.0.fetch_or(1, Ordering::AcqRel);
        0.
    } else {
        sum.clamp(-1., 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_bad_channel_mutes_all_streams_until_explicit_rearm() {
        let guard = Cutout::new();
        for sample in [f32::NAN, f32::NEG_INFINITY, f32::INFINITY, 8., -8., 1e22] {
            assert!(guard.block(&[[0.1, sample]]));
            let trip = guard.incident().unwrap();
            assert!(guard.block(&[[0., 0.]; 256]));
            assert!(std::thread::scope(|s| s
                .spawn(|| guard.block(&[[0.1, 0.2]]))
                .join()
                .unwrap()));
            guard.rearm(trip);
            assert!(!guard.block(&[[0.1, -0.1]]));
            assert!(guard.block(&[[sample, 0.]]));
            guard.rearm(trip);
            assert!(guard.block(&[[0., 0.]]));
            guard.rearm(guard.incident().unwrap());
        }
    }

    #[test]
    fn rail_detection_spans_chunks_but_normal_peaks_reset_it() {
        let guard = Cutout::new();
        assert!(!guard.block(&[[0., 0.]]));
        for _ in 0..4 {
            assert!(!guard.block(&[[1., 0.]; 511]));
            assert!(!guard.block(&[[0.4, -0.2]]));
        }
        for _ in 0..7 {
            assert!(!guard.block(&[[-1., 0.]; 64]));
        }
        assert!(guard.block(&[[1., 0.]; 64]));
        guard.rearm(guard.incident().unwrap());
        assert!(!guard.block(&[[1., 0.]; 256]));
    }
}
