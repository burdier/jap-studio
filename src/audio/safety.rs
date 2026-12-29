//! Shared live-output interlock. Only a manual, incident-specific action can
//! clear a fault. The audio threads exchange a single lock-free word.
use std::sync::atomic::{AtomicU32, Ordering};

mod detector;
pub(super) use detector::Detector;
/// Internal float buses need room above full scale. Reject non-finite and
/// extreme values before stateful processors, mono summing or encoding.
#[inline]
pub(super) fn valid_bus_sample(value: f32) -> bool {
    value.abs() < 64.
}

pub(crate) static MONITORS: Cutout = Cutout::new();

macro_rules! codes {
    ($name:ident, $($variant:ident),+) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub(crate) enum $name { $($variant),+ }
        impl $name {
            fn decode(value: u32) -> Self {
                [$(Self::$variant),+][value as usize]
            }
        }
    }
}
codes!(
    Source, Playback, Instrument, Drums, Preview, Input, Device, Manual
);
codes!(
    Fault, Manual, Invalid, Peak, Growth, Rails, Energy, Offset, Noise, Format
);

// Low nibble = 1 + cause, next nibble = stream. High bits = generation.
// Only trip() writes these fields, so decode() never consumes external data.
const FLAGS: u32 = 255;
pub(crate) struct Cutout(AtomicU32);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Incident(u32);

impl Incident {
    pub fn reason(self) -> Fault {
        Fault::decode((self.0 & 15) - 1)
    }
    pub fn source(self) -> Source {
        Source::decode((self.0 >> 4) & 15)
    }
}

impl Cutout {
    pub(super) const fn new() -> Self {
        Self(AtomicU32::new(0))
    }
    pub(crate) fn probe_epoch(&self) -> u32 {
        self.state()
    }
    pub(super) fn state(&self) -> u32 {
        self.0.load(Ordering::Acquire)
    }
    pub(super) fn muted(state: u32) -> bool {
        state & FLAGS != 0
    }
    pub(crate) fn incident(&self) -> Option<Incident> {
        let state = self.state();
        Self::muted(state).then_some(Incident(state))
    }

    pub(super) fn trip(&self, source: Source, reason: Fault) {
        let state = self.state();
        if !Self::muted(state) {
            let tagged = state | ((source as u32) << 4) | (reason as u32 + 1);
            // A simultaneous trip wins. Keep its original source and reason.
            let _ = self
                .0
                .compare_exchange(state, tagged, Ordering::AcqRel, Ordering::Acquire);
        }
    }
    pub(crate) fn mute(&self) {
        self.trip(Source::Manual, Fault::Manual);
    }
    pub(crate) fn rearm(&self, incident: Incident) {
        let next = (incident.0 & !FLAGS).wrapping_add(FLAGS + 1);
        let _ = self
            .0
            .compare_exchange(incident.0, next, Ordering::AcqRel, Ordering::Acquire);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_fault_survives_manual_mute_and_stale_clicks_across_threads() {
        let gate = Cutout::new();
        gate.trip(Source::Instrument, Fault::Peak);
        let first = gate.incident().unwrap();
        std::thread::scope(|s| s.spawn(|| gate.mute()).join().unwrap());
        assert_eq!(first, gate.incident().unwrap());
        assert_eq!(
            (first.reason(), first.source()),
            (Fault::Peak, Source::Instrument)
        );
        gate.rearm(first);
        assert!(gate.incident().is_none());
        gate.mute();
        gate.rearm(first);
        assert_eq!(gate.incident().unwrap().reason(), Fault::Manual);
    }
}
