//! Project tracks. No voices, devices, or screen coordinates.
//! Instrument assignment is musical state; the UI only presents it.
use super::{fx::FxChain, model::InstrumentId, weave::WeaveRule};
use std::{
    borrow::Cow,
    sync::atomic::{AtomicU32, Ordering},
};
mod batch;
mod management;
mod mix;
pub use mix::{EffectiveMix, UNITY_LEVEL, effective_mix};
mod snapshot;
mod validation;
pub use batch::{
    TrackBatch, TrackBatchEdit, TrackBatchError, TrackBatchResult, TrackRef, apply_track_batch,
};
pub use management::{TrackEdit, edit_tracks, set_thread_members};
pub use snapshot::{TrackMix, TrackSnapshot, TrackSnapshotEntry};
pub use validation::{
    validate_track_layout, validate_track_layout_with_hilos, validate_track_structure,
};

pub const TRACK_COUNT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TrackId(pub u32);
pub const MASTER_TRACK_ID: TrackId = TrackId(0);
static NEXT_TRACK_ID: AtomicU32 = AtomicU32::new(9);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackKind {
    Drum,
    Synth,
    Effect,
    Audio,
    Group,
}

/// Distribution of a Thread's notes across its child tracks with instruments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiloMode {
    Layer,
    RoundRobin,
}
impl Default for HiloMode {
    fn default() -> Self {
        Self::Layer
    }
}

impl TrackKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Drum => "Drum",
            Self::Synth => "Synth",
            Self::Effect => "Return",
            Self::Audio => "Audio",
            Self::Group => "Group",
        }
    }
}

/// Post-fader auxiliary send from a track or group to a Return bus (`TrackKind::Effect`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackSend {
    pub target: TrackId,
    /// Level 0–100 (100 = 0 dB unity).
    pub amount: u8,
}

impl TrackSend {
    pub fn gain(self) -> f32 {
        f32::from(self.amount.min(100)) / 100.0
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: TrackId,
    pub name: Cow<'static, str>,
    pub kind: TrackKind,
    /// Assigned instance ID; different tracks can use the same instrument type.
    pub instrument: Option<InstrumentId>,
    /// Track explicitly armed to receive live MIDI (allows playing multiple tracks at once).
    pub midi_enabled: bool,
    pub muted: bool,
    pub solo: bool,
    pub parent: Option<TrackId>,
    /// Only groups can act as a Thread. Their child tracks are the branches.
    pub hilo: Option<HiloMode>,
    /// Branch sequence for Weave; `None` uses automatic round-robin.
    pub weave_rule: Option<WeaveRule>,
    /// Recursive FX topology; project data, no DSP instances.
    pub chain: FxChain,
    /// Post-fader sends to Return buses (`TrackKind::Effect`).
    pub sends: Vec<TrackSend>,
}

/// Plugin identity. The VST3 variant reserves the contract; its host does not exist yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackDevice {
    Hay { catalog_id: String },
    Vst3 { class_id: String },
}

impl Track {
    pub fn new(name: impl Into<String>, kind: TrackKind) -> Self {
        Self {
            id: loop {
                let id = NEXT_TRACK_ID.fetch_add(1, Ordering::Relaxed);
                if super::edit_ids::accepts(id.into()) {
                    break TrackId(id);
                }
            },
            name: Cow::Owned(name.into()),
            kind,
            instrument: None,
            midi_enabled: false,
            muted: false,
            solo: false,
            parent: None,
            hilo: None,
            weave_rule: None,
            chain: FxChain::new(),
            sends: Vec::new(),
        }
    }
    pub fn is_return(&self) -> bool {
        self.kind == TrackKind::Effect
    }
    pub fn send_amount(&self, target: TrackId) -> u8 {
        self.sends
            .iter()
            .find(|s| s.target == target)
            .map_or(0, |s| s.amount.min(100))
    }
    pub fn set_send(&mut self, target: TrackId, amount: u8) {
        if self.id == target || self.is_return() {
            return;
        }
        let amount = amount.min(100);
        if amount == 0 {
            self.sends.retain(|s| s.target != target);
        } else if let Some(existing) = self.sends.iter_mut().find(|s| s.target == target) {
            existing.amount = amount;
        } else {
            self.sends.push(TrackSend { target, amount });
        }
    }
    /// Prevents collisions when re-inserting tracks after opening a project.
    pub fn reserve_restored_id(id: TrackId) -> Result<(), String> {
        let next = id.0.checked_add(1).ok_or("Track IDs exhausted")?;
        NEXT_TRACK_ID.fetch_max(next, Ordering::Relaxed);
        Ok(())
    }
    pub fn accepts_clips(&self) -> bool {
        self.kind != TrackKind::Group || self.hilo.is_some()
    }

    pub fn is_pure_drum(&self) -> bool {
        self.kind == TrackKind::Drum && self.instrument.is_none() && self.hilo.is_none()
    }

    pub fn is_audible(&self, solo_active: bool) -> bool {
        !self.muted && (!solo_active || self.solo)
    }
}

pub fn has_solo(tracks: &[Track]) -> bool {
    tracks.iter().any(|track| track.solo)
}

pub const DEMO_TRACKS: [Track; TRACK_COUNT] = [
    track(1, "Kick", TrackKind::Drum),
    track(2, "Snare", TrackKind::Drum),
    track(3, "Hi-Hat", TrackKind::Drum),
    track(4, "Tom", TrackKind::Drum),
    track(5, "Bass", TrackKind::Synth),
    track(6, "Keys", TrackKind::Synth),
    track(7, "FX", TrackKind::Effect),
    track(8, "Vox", TrackKind::Audio),
];

const fn track(id: u32, name: &'static str, kind: TrackKind) -> Track {
    Track {
        id: TrackId(id),
        name: Cow::Borrowed(name),
        kind,
        instrument: None,
        midi_enabled: false,
        muted: false,
        solo: false,
        parent: None,
        hilo: None,
        weave_rule: None,
        chain: FxChain::new(),
        sends: Vec::new(),
    }
}

/// Assigns an instrument to a track and removes it from any other track.
/// Returns the previous track index when the instrument moved from elsewhere.
pub fn assign_instrument(
    tracks: &mut [Track],
    index: usize,
    instrument: InstrumentId,
) -> Option<usize> {
    if index >= tracks.len() || tracks[index].kind == TrackKind::Group {
        return None;
    }
    let previous = tracks
        .iter()
        .position(|track| track.instrument == Some(instrument));
    if let Some(previous) = previous {
        tracks[previous].instrument = None;
    }
    tracks[index].instrument = Some(instrument);
    previous.filter(|&previous| previous != index)
}

#[cfg(test)]
mod tests {
    use super::{DEMO_TRACKS, TRACK_COUNT, assign_instrument, has_solo};
    use crate::musical::model::InstrumentId;
    use std::collections::HashSet;

    #[test]
    fn demo_tracks_have_unique_ids_and_a_free_instrument_slot() {
        assert_eq!(DEMO_TRACKS.len(), TRACK_COUNT);
        let mut ids = HashSet::new();
        for track in DEMO_TRACKS {
            assert!(ids.insert(track.id), "Duplicate ID: {:?}", track.id);
            assert!(track.instrument.is_none());
        }
    }

    #[test]
    fn assigning_moves_the_single_instrument_between_tracks() {
        let mut tracks = DEMO_TRACKS;
        let piano = InstrumentId(1);
        assert_eq!(assign_instrument(&mut tracks, 1, piano), None);
        assert_eq!(tracks[1].instrument, Some(piano));
        assert_eq!(assign_instrument(&mut tracks, 4, piano), Some(1));
        assert_eq!(tracks[1].instrument, None);
        assert_eq!(tracks[4].instrument, Some(piano));
        assert_eq!(assign_instrument(&mut tracks, 4, piano), None);
        assert_eq!(tracks[4].instrument, Some(piano));
        assert_eq!(assign_instrument(&mut tracks, TRACK_COUNT, piano), None);
    }

    #[test]
    fn mute_and_solo_define_a_reproducible_audibility_policy() {
        let mut tracks = DEMO_TRACKS;
        tracks[1].muted = true;
        tracks[4].solo = true;
        assert!(!tracks[0].is_audible(has_solo(&tracks)));
        assert!(!tracks[1].is_audible(has_solo(&tracks)));
        assert!(tracks[4].is_audible(has_solo(&tracks)));
    }
}
