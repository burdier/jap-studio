//! Staged routing edits belong to the rack until Apply.
use crate::ui::DawApp;
use elevate::musical::track::{HiloMode, Track, TrackId, TrackKind, set_thread_members};

pub(in crate::ui) struct ThreadDraft {
    pub owner: TrackId,
    pub group: Option<TrackId>,
    pub members: Vec<TrackId>,
    pub mode: HiloMode,
    revision: u64,
}

impl ThreadDraft {
    pub fn eligible(track: &Track, group: Option<TrackId>) -> bool {
        track.instrument.is_some()
            && !track.is_return()
            && (track.parent.is_none() || track.parent == group)
    }
}

impl DawApp {
    pub(in crate::ui) fn thread_bus(&self, track: &Track) -> Option<&Track> {
        let id = if track.kind == TrackKind::Group {
            track.id
        } else {
            track.parent?
        };
        self.tracks.iter().find(|t| t.id == id)
    }

    pub(in crate::ui) fn toggle_thread_editor(&mut self) {
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return;
        };
        if self.fx.thread.take().is_some_and(|d| d.owner == track.id) {
            return;
        }
        let bus = self.thread_bus(track);
        let group = bus.map(|t| t.id);
        self.fx.thread = Some(ThreadDraft {
            owner: track.id,
            group,
            mode: bus.and_then(|t| t.hilo).unwrap_or(HiloMode::RoundRobin),
            members: self
                .tracks
                .iter()
                .filter(|t| {
                    ThreadDraft::eligible(t, group)
                        && (t.id == track.id || (group.is_some() && t.parent == group))
                })
                .map(|t| t.id)
                .collect(),
            revision: self.track_revision,
        });
    }

    pub(in crate::ui) fn apply_thread_editor(&mut self) {
        let Some(draft) = &self.fx.thread else { return };
        if draft.revision != self.track_revision
            || self
                .tracks
                .get(self.cursor_row)
                .is_none_or(|t| t.id != draft.owner)
        {
            self.fx.thread = None;
            self.status_message = "Tracks changed. Reopen Thread to refresh the list.".into();
            return;
        }
        let owner = draft.owner;
        match set_thread_members(&self.tracks, draft.group, &draft.members, draft.mode)
            .and_then(|(tracks, sources, group)| self.commit_thread(tracks, sources, group, owner))
        {
            Ok(()) => self.fx.thread = None,
            Err(error) => self.status_message = error,
        }
    }
}
