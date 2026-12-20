//! Playback can hear a drag while the project, undo and export keep committed notes.
use super::{DawApp, DrumScore, MidiClip};
use elevate::musical::{
    drums::{DrumPlaybackSource, DrumSession, arrangement_pattern},
    track::effective_mix,
};
use std::borrow::Cow;

impl DawApp {
    pub(in crate::ui) fn publish_roll_preview(&mut self) {
        if self.player.is_none() {
            return;
        }
        if self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|clip| self.clip_routes_to_drums(clip))
        {
            self.publish_drum_edit();
        } else {
            self.queue_mix_snapshot(None, false);
        }
    }

    pub(super) fn drum_score(&self) -> Result<Option<DrumScore>, String> {
        let preview = self
            .piano_roll
            .drag_preview()
            .filter(|clip| self.clip_routes_to_drums(clip));
        let session = self.pattern_editor.playback_session()?;
        self.build_drum_score(|_| true, session, preview)
    }

    pub(in crate::ui) fn drum_score_for_tracks(
        &self,
        includes: impl Fn(usize) -> bool,
    ) -> Result<Option<DrumScore>, String> {
        self.build_drum_score(includes, Cow::Borrowed(&self.pattern_editor.session), None)
    }

    fn build_drum_score(
        &self,
        includes: impl Fn(usize) -> bool,
        session: Cow<'_, DrumSession>,
        preview: Option<&MidiClip>,
    ) -> Result<Option<DrumScore>, String> {
        if session.source == DrumPlaybackSource::Arrangement || preview.is_some() {
            let mut clips = Vec::new();
            for clip in self
                .timeline
                .midi_clip
                .iter()
                .chain(&self.timeline.other_midi_clips)
            {
                let Some(target) = clip.drum_target else {
                    continue;
                };
                if !includes(clip.track)
                    || !self.clip_routes_to_drums(clip)
                    || target.kit != session.kit.id
                {
                    continue;
                }
                let mut projected = Cow::Borrowed(clip);
                if let Some(edit) = preview.filter(|edit| edit.id == clip.id) {
                    projected = Cow::Borrowed(edit);
                } else if matches!(session, Cow::Owned(_))
                    && target.linked
                    && target.pattern == session.active
                {
                    projected.to_mut().refresh_drum_link(&session)?;
                }
                clips.push(projected);
            }
            let pattern = arrangement_pattern(clips.iter().map(|clip| clip.as_ref()), |clip| {
                self.drum_track_audible(clip.track)
            })?;
            return Ok(pattern.map(|pattern| DrumScore {
                pattern,
                repeat: false,
            }));
        }
        if session.source == DrumPlaybackSource::Song && session.song.is_empty() {
            return Ok(None);
        }
        Ok(session.playback_pattern()?.map(|pattern| DrumScore {
            pattern: pattern.into_owned(),
            repeat: true,
        }))
    }

    fn drum_track_audible(&self, index: usize) -> bool {
        if self.pattern_editor.session.kit.bus.solo {
            return self.tracks.get(index).is_some_and(|track| {
                !track.muted
                    && track
                        .parent
                        .and_then(|id| self.tracks.iter().find(|item| item.id == id))
                        .is_none_or(|parent| !parent.muted)
            });
        }
        effective_mix(&self.tracks, &self.track_levels, &self.track_pans, index).audible
    }
}
