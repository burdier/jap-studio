//! Synchronizes Pattern or Song occurrences with independent Arrangement lanes.
use super::Timeline;
use crate::ui::{
    CenterView, DawApp,
    pattern_editor::{MPC_BANK_COUNT, MPC_PAD_COUNT},
    workspace_focus::Panel,
};
use elevate::musical::{
    clip::{CapturedNote, MidiClip},
    drums::{
        DrumClipTarget, DrumKitId, DrumPattern, DrumPatternId, DrumPlaybackSource, DrumSession,
        DrumSongCell, apply_mapped_drum_notes, map_midi_notes_to_drum_pieces, piece_pattern,
    },
    model::{InstrumentId, NoteEvent},
    time::{PPQ, Tick},
    track::{Track, TrackKind},
};
use std::collections::{BTreeSet, HashSet};

impl Timeline {
    pub(in crate::ui) fn refresh_drum_links(
        &mut self,
        session: &DrumSession,
        pattern: DrumPatternId,
    ) -> Result<(), String> {
        for clip in self.midi_clip.iter_mut().chain(&mut self.other_midi_clips) {
            if clip
                .drum_target
                .is_some_and(|target| target.linked && target.pattern == pattern)
            {
                clip.refresh_drum_link(session)?;
            }
        }
        Ok(())
    }

    /// If a kit piece is deleted, unlinks its destination in Arrangement clips
    /// while preserving its MIDI notes so the project remains valid.
    pub(in crate::ui) fn detach_removed_drum_piece(&mut self, kit: DrumKitId, piece: InstrumentId) {
        for clip in self.midi_clip.iter_mut().chain(&mut self.other_midi_clips) {
            if clip
                .drum_target
                .is_some_and(|target| target.kit == kit && target.piece == piece)
            {
                clip.drum_target = None;
            }
        }
    }

    /// If a pattern is deleted, freezes Arrangement clips that were linked to it.
    pub(in crate::ui) fn detach_removed_drum_pattern(&mut self, pattern: DrumPatternId) {
        for clip in self.midi_clip.iter_mut().chain(&mut self.other_midi_clips) {
            if clip
                .drum_target
                .is_some_and(|target| target.linked && target.pattern == pattern)
            {
                clip.detach_drum_link();
            }
        }
    }

    fn resolve_drum_piece_track(
        &self,
        tracks: &mut Vec<Track>,
        used_tracks: &mut HashSet<usize>,
        kit_id: DrumKitId,
        piece_id: InstrumentId,
        piece_name: &str,
    ) -> usize {
        let is_piece = |clip: &MidiClip| {
            tracks.get(clip.track).is_some_and(Track::is_pure_drum)
                && clip
                    .drum_target
                    .is_some_and(|target| target.kit == kit_id && target.piece == piece_id)
        };
        let existing = self
            .midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter(|clip| is_piece(clip) && clip.drum_target.is_some_and(|target| target.linked))
            .chain(
                self.midi_clip
                    .iter()
                    .chain(&self.other_midi_clips)
                    .filter(|clip| is_piece(clip)),
            )
            .map(|clip| clip.track)
            .find(|index| {
                !used_tracks.contains(index) && tracks.get(*index).is_some_and(Track::is_pure_drum)
            });
        let track = existing
            .or_else(|| {
                tracks.iter().enumerate().position(|(index, track)| {
                    track.kind == TrackKind::Drum
                        && track.instrument.is_none()
                        && track.hilo.is_none()
                        && !used_tracks.contains(&index)
                        && track.name.eq_ignore_ascii_case(piece_name)
                        && self
                            .midi_clip
                            .iter()
                            .chain(&self.other_midi_clips)
                            .all(|clip| clip.track != index || is_piece(clip))
                })
            })
            .unwrap_or_else(|| {
                let index = tracks.len();
                tracks.push(Track::new(piece_name.to_string(), TrackKind::Drum));
                index
            });
        used_tracks.insert(track);
        track
    }

    fn linked_pattern_beats(
        &self,
        kit_id: DrumKitId,
        pattern_id: DrumPatternId,
        default_start_beat: f64,
    ) -> Vec<f64> {
        let existing_beats: BTreeSet<i64> = self
            .midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter(|clip| {
                clip.drum_target.is_some_and(|target| {
                    target.linked && target.kit == kit_id && target.pattern == pattern_id
                })
            })
            .map(|clip| (clip.start_beat * PPQ as f64).round() as i64)
            .collect();
        if existing_beats.is_empty() {
            vec![default_start_beat.max(0.0)]
        } else {
            existing_beats
                .into_iter()
                .map(|ticks| ticks as f64 / PPQ as f64)
                .collect()
        }
    }

    fn has_linked_piece_clip_at(
        &self,
        track_idx: usize,
        kit_id: DrumKitId,
        piece_id: InstrumentId,
        pattern_id: DrumPatternId,
        beat: f64,
    ) -> bool {
        self.midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .any(|clip| {
                clip.track == track_idx
                    && clip.drum_target.is_some_and(|target| {
                        target.linked
                            && target.kit == kit_id
                            && target.piece == piece_id
                            && target.pattern == pattern_id
                    })
                    && ((clip.start_beat - beat).abs() * PPQ as f64) < 1.0
            })
    }

    fn build_linked_pattern_clips(
        &self,
        kit_id: DrumKitId,
        source: &DrumPattern,
        beats: &[f64],
        target_tracks: &[(usize, InstrumentId, String)],
    ) -> Result<Vec<MidiClip>, String> {
        let swung = source.swung_notes()?;
        let mut new_clips = Vec::new();
        for beat in beats {
            for (track_idx, piece_id, piece_name) in target_tracks {
                if self.has_linked_piece_clip_at(*track_idx, kit_id, *piece_id, source.id, *beat) {
                    continue;
                }
                let mut clip = MidiClip::new(
                    format!("{} · {piece_name}", source.name),
                    *track_idx,
                    *beat,
                    piece_pattern(&swung, *piece_id)?,
                );
                clip.drum_target = Some(DrumClipTarget {
                    kit: kit_id,
                    piece: *piece_id,
                    pattern: source.id,
                    linked: true,
                });
                new_clips.push(clip);
            }
        }
        Ok(new_clips)
    }

    fn count_linked_pattern_clips(&self, kit_id: DrumKitId, pattern_id: DrumPatternId) -> usize {
        self.midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter(|clip| {
                clip.drum_target.is_some_and(|target| {
                    target.linked && target.kit == kit_id && target.pattern == pattern_id
                })
            })
            .count()
    }
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct DrumMidiSyncOptions {
    pub target_piece: Option<InstrumentId>,
    pub prefer_mpc_linear: bool,
    pub start_beat: f64,
    pub replace_target_piece: bool,
    pub switch_source: bool,
}

impl DawApp {
    pub(in crate::ui) fn is_pure_drum_track(&self, track_index: usize) -> bool {
        self.tracks
            .get(track_index)
            .is_some_and(Track::is_pure_drum)
    }

    pub(in crate::ui) fn detach_non_drum_clip_targets(&mut self) -> bool {
        let mut changed = false;
        let mut cleared_ids = Vec::new();
        for clip in self
            .timeline
            .midi_clip
            .iter_mut()
            .chain(&mut self.timeline.other_midi_clips)
        {
            if clip.clear_non_drum_target(&self.tracks) {
                changed = true;
                cleared_ids.push(clip.id);
            }
        }
        if let Some(opened) = &mut self.piano_roll.opened_clip
            && cleared_ids.contains(&opened.id)
        {
            opened.drum_target = None;
        }
        changed
    }

    pub(in crate::ui) fn linked_drum_piece_for_track(
        &self,
        track_index: usize,
    ) -> Option<InstrumentId> {
        if !self.is_pure_drum_track(track_index) {
            return None;
        }
        let session = &self.pattern_editor.session;
        let from_clip = self
            .timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .filter(|clip| clip.track == track_index)
            .filter_map(|clip| clip.drum_target)
            .filter(|target| target.kit == session.kit.id)
            .map(|target| target.piece)
            .find(|piece_id| session.kit.pieces.iter().any(|p| p.id == *piece_id));
        if from_clip.is_some() {
            return from_clip;
        }
        let name = self.tracks.get(track_index)?.name.as_ref();
        session
            .kit
            .pieces
            .iter()
            .find(|piece| piece.name.eq_ignore_ascii_case(name))
            .map(|piece| piece.id)
    }

    pub(in crate::ui) fn has_linked_drum_clips(&self, pattern_id: DrumPatternId) -> bool {
        let kit_id = self.pattern_editor.session.kit.id;
        self.timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .any(|clip| {
                self.is_pure_drum_track(clip.track)
                    && clip.drum_target.is_some_and(|target| {
                        target.linked && target.kit == kit_id && target.pattern == pattern_id
                    })
            })
    }

    pub(in crate::ui) fn open_drum_piece_in_editor(
        &mut self,
        pattern_id: DrumPatternId,
        piece_id: InstrumentId,
    ) {
        let _ = self.pattern_editor.session.select(pattern_id);
        if let Some(lane) = self
            .pattern_editor
            .session
            .kit
            .pieces
            .iter()
            .position(|piece| piece.id == piece_id)
        {
            self.pattern_editor.cursor_lane = lane;
            self.pattern_editor.mpc.bank = (lane / MPC_PAD_COUNT).min(MPC_BANK_COUNT - 1);
            self.pattern_editor.mpc.selected_pad = lane % MPC_PAD_COUNT;
            self.pattern_editor.steps_scroll.scroll_to_item(lane);
        }
        self.pattern_editor.roll.piece = None;
        self.pattern_editor.roll.reset_selection();
        self.pattern_editor.mixer_open = false;
        self.center_view = CenterView::Session;
        self.workspace_focus.active = Panel::Center;
        self.sync_midi_focus();
    }

    pub(in crate::ui) fn send_drums_to_arrangement(&mut self) {
        let result = if self.pattern_editor.session.source == DrumPlaybackSource::Song
            && !self.pattern_editor.session.song.is_empty()
        {
            self.place_drum_clips()
        } else {
            let active = self.pattern_editor.session.active;
            self.sync_drum_pattern_with_arrangement(active, self.timeline.edit_beat(), true)
        };
        match result {
            Ok(count) => {
                self.status_message =
                    format!("✓ {count} clips synced · Stepper/MPC ⇄ Arrangement active");
            }
            Err(error) => self.status_message = error,
        }
    }

    pub(in crate::ui) fn place_drum_copy_at_cursor(&mut self) {
        match self.place_drum_clips() {
            Ok(count) => {
                self.status_message =
                    format!("{count} MIDI clips placed at cursor · Drums synced to Arrangement");
            }
            Err(error) => self.status_message = error,
        }
    }

    fn commit_appended_drum_tracks(&mut self, tracks: Vec<Track>) {
        if tracks.len() == self.tracks.len() {
            return;
        }
        let source_count = self.tracks.len();
        let sources = (0..tracks.len())
            .map(|index| (index < source_count).then_some(index))
            .collect();
        let mut levels = self.track_levels.clone();
        let mut pans = self.track_pans.clone();
        levels.resize(tracks.len(), 75);
        pans.resize(tracks.len(), 50);
        self.commit_track_plan(
            tracks,
            sources,
            levels,
            pans,
            self.selected_tracks.clone(),
            true,
            false,
            None,
        );
    }

    fn build_song_occurrence_clips(
        session: &DrumSession,
        piece_tracks: &[usize],
        occurrences: &[DrumSongCell],
        origin: f64,
        capacity: usize,
    ) -> Result<Vec<MidiClip>, String> {
        let mut clips = Vec::with_capacity(capacity);
        for cell in occurrences {
            let source = session
                .pattern(cell.pattern)
                .ok_or("Song pattern does not exist")?;
            let beat = origin + cell.at.0 as f64 / PPQ as f64;
            let swung = source.swung_notes()?;
            for (&track, piece) in piece_tracks.iter().zip(&session.kit.pieces) {
                let mut clip = MidiClip::new(
                    format!("{} · {}", source.name, piece.name),
                    track,
                    beat,
                    piece_pattern(&swung, piece.id)?,
                );
                clip.drum_target = Some(DrumClipTarget {
                    kit: session.kit.id,
                    piece: piece.id,
                    pattern: source.id,
                    linked: true,
                });
                clips.push(clip);
            }
        }
        Ok(clips)
    }

    /// Refreshes already-linked Arrangement clips for `pattern_id` and creates any missing
    /// `TrackKind::Drum` lanes and linked `MidiClip`s without duplicating existing occurrences.
    pub(in crate::ui) fn sync_drum_pattern_with_arrangement(
        &mut self,
        pattern_id: DrumPatternId,
        default_start_beat: f64,
        switch_source: bool,
    ) -> Result<usize, String> {
        if self.pattern_editor.session.kit.pieces.is_empty() {
            return Err("Add a sample to Drums before syncing to Arrangement".into());
        }
        self.detach_non_drum_clip_targets();
        self.timeline
            .refresh_drum_links(&self.pattern_editor.session, pattern_id)?;

        let session = &self.pattern_editor.session;
        let kit_id = session.kit.id;
        let source = session
            .pattern(pattern_id)
            .ok_or("Active drum pattern no longer exists")?;
        let active_pieces: HashSet<InstrumentId> =
            source.notes.notes().iter().map(|n| n.instrument).collect();
        let beats = self
            .timeline
            .linked_pattern_beats(kit_id, pattern_id, default_start_beat);

        let mut tracks = self.tracks.clone();
        let mut used_tracks = HashSet::new();
        let target_tracks: Vec<_> = session
            .kit
            .pieces
            .iter()
            .filter(|piece| active_pieces.is_empty() || active_pieces.contains(&piece.id))
            .map(|piece| {
                let track = self.timeline.resolve_drum_piece_track(
                    &mut tracks,
                    &mut used_tracks,
                    kit_id,
                    piece.id,
                    &piece.name,
                );
                (track, piece.id, piece.name.clone())
            })
            .collect();
        if tracks.len() > 256 {
            return Err("Arrangement supports up to 256 tracks".into());
        }

        let new_clips =
            self.timeline
                .build_linked_pattern_clips(kit_id, source, &beats, &target_tracks)?;
        let existing_clips =
            self.timeline.other_midi_clips.len() + usize::from(self.timeline.midi_clip.is_some());
        if new_clips.len().saturating_add(existing_clips) > 4096 {
            return Err("Arrangement supports up to 4096 MIDI clips".into());
        }
        self.commit_appended_drum_tracks(tracks);
        for clip in new_clips {
            self.timeline.insert_midi_clip(clip);
        }
        if let Some((first_track, _, _)) = target_tracks.first()
            && self.center_view == CenterView::Arrangement
        {
            self.select_track(*first_track, false, false);
        }
        if switch_source {
            self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        }
        self.publish_drum_edit();
        self.publish_clip_edit();
        self.refresh_project_dirty();
        Ok(self.timeline.count_linked_pattern_clips(kit_id, pattern_id))
    }

    /// Maps MIDI notes into the active Drums pattern (Stepper/MPC) and synchronizes the linked
    /// `TrackKind::Drum` clips in Arrangement so both views stay unified.
    pub(in crate::ui) fn apply_midi_notes_to_drums_and_sync(
        &mut self,
        notes: &[elevate::musical::clip::CapturedNote],
        options: DrumMidiSyncOptions,
        history_label: &str,
    ) -> Result<(usize, usize), String> {
        if self.pattern_editor.session.kit.pieces.is_empty() {
            return Err("Load at least 1 sample into Drums first".into());
        }
        let mapped = map_midi_notes_to_drum_pieces(
            &self.pattern_editor.session.kit.pieces,
            notes,
            options.target_piece,
            options.prefer_mpc_linear,
        );
        if mapped.is_empty() {
            return Err("MIDI source has no notes to insert into Drums".into());
        }
        let bar_ticks = self.timeline.meter.ticks_per_bar().max(1);
        let replace_piece = if options.replace_target_piece {
            options.target_piece
        } else {
            None
        };
        let added = apply_mapped_drum_notes(
            &mut self.pattern_editor.session.active_pattern_mut().notes,
            &mapped,
            bar_ticks,
            replace_piece,
        )?;
        let active = self.pattern_editor.session.active;
        let synced_clips = self.sync_drum_pattern_with_arrangement(
            active,
            options.start_beat,
            options.switch_source,
        )?;
        self.commit_history_now(history_label);
        Ok((added, synced_clips))
    }

    pub(in crate::ui) fn notes_to_captured(notes: &[NoteEvent]) -> Vec<CapturedNote> {
        notes
            .iter()
            .map(|note| CapturedNote {
                start: note.start,
                duration: note.duration,
                pitch: note.pitch,
                velocity: note.velocity,
                release_velocity: note.expression.release_velocity,
            })
            .collect()
    }

    pub(in crate::ui) fn send_selected_midi_clip_to_drums(&mut self) {
        let Some(clip) = self.timeline.midi_clip.clone() else {
            return;
        };
        let captured = Self::notes_to_captured(clip.notes());
        let switch_source = self.center_view == CenterView::Arrangement;
        match self.apply_midi_notes_to_drums_and_sync(
            &captured,
            DrumMidiSyncOptions {
                target_piece: None,
                prefer_mpc_linear: false,
                start_beat: clip.start_beat,
                replace_target_piece: false,
                switch_source,
            },
            "Sync MIDI clip to Drums & Arrangement",
        ) {
            Ok((added, synced)) => {
                self.status_message = format!(
                    "🥁 \"{}\" ({added} hits) → Stepper/MPC & {synced} Arrangement clips synced",
                    clip.name
                );
            }
            Err(error) => self.status_message = error,
        }
    }

    fn place_drum_clips(&mut self) -> Result<usize, String> {
        let session = &self.pattern_editor.session;
        if session.kit.pieces.is_empty() {
            return Err("Add a sample to the sequencer before sending it".into());
        }
        let mut tracks = self.tracks.clone();
        let mut used_tracks = HashSet::new();
        let piece_tracks: Vec<_> = session
            .kit
            .pieces
            .iter()
            .map(|piece| {
                self.timeline.resolve_drum_piece_track(
                    &mut tracks,
                    &mut used_tracks,
                    session.kit.id,
                    piece.id,
                    &piece.name,
                )
            })
            .collect();
        if tracks.len() > 256 {
            return Err("Arrangement supports up to 256 tracks".into());
        }
        let occurrences = match session.source {
            DrumPlaybackSource::Song => {
                if session.song.is_empty() {
                    return Err("Add a pattern to Song before sending it".into());
                }
                session.song.clone()
            }
            _ => vec![DrumSongCell {
                at: Tick(0),
                pattern: session.active,
            }],
        };
        let count = piece_tracks
            .len()
            .checked_mul(occurrences.len())
            .ok_or("Too many MIDI clips")?;
        let existing_clips =
            self.timeline.other_midi_clips.len() + usize::from(self.timeline.midi_clip.is_some());
        if count.saturating_add(existing_clips) > 4096 {
            return Err("Arrangement supports up to 4096 MIDI clips".into());
        }
        let clips = Self::build_song_occurrence_clips(
            session,
            &piece_tracks,
            &occurrences,
            self.timeline.edit_beat(),
            count,
        )?;
        self.commit_appended_drum_tracks(tracks);
        for clip in clips {
            self.timeline.insert_midi_clip(clip);
        }
        self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        self.publish_drum_edit();
        Ok(count)
    }
}
