//! Reading session tracks and mix with stable identities, without views or DSP.
use super::{Track, TrackId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrackMix {
    /// Fader from 0 to 100; 75 represents unity in the current adapter.
    pub level: i32,
    /// Pan from 0 to 100; 50 is center.
    pub pan: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackSnapshotEntry {
    pub track: Track,
    pub mix: TrackMix,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackSnapshot {
    /// Session revision captured by the controller.
    pub revision: u64,
    pub entries: Vec<TrackSnapshotEntry>,
}

impl TrackSnapshot {
    pub fn capture(
        tracks: &[Track],
        levels: &[i32],
        pans: &[i32],
        revision: u64,
    ) -> Result<Self, String> {
        if tracks.len() != levels.len() || tracks.len() != pans.len() {
            return Err("Tracks and mix controls misaligned".into());
        }
        let mut ids = std::collections::HashSet::new();
        let entries = tracks
            .iter()
            .zip(levels.iter().zip(pans))
            .map(|(track, (&level, &pan))| {
                if !ids.insert(track.id) {
                    return Err("Duplicate track ID".into());
                }
                if !(0..=100).contains(&level) || !(0..=100).contains(&pan) {
                    return Err("Level or pan out of range".into());
                }
                Ok(TrackSnapshotEntry {
                    track: track.clone(),
                    mix: TrackMix { level, pan },
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(Self { revision, entries })
    }

    pub fn get(&self, id: TrackId) -> Option<&TrackSnapshotEntry> {
        self.entries.iter().find(|entry| entry.track.id == id)
    }
}
