//! Idempotent drum-to-Arrangement synchronization, spacing preservation, and duplicate pruning.
use super::Timeline;
use crate::ui::{CenterView, DawApp};
use elevate::musical::{
    clip::{ClipId, MidiClip},
    drums::{
        DrumClipTarget, DrumKitId, DrumPatternId, DrumPlaybackSource, DrumSession, DrumSongCell,
        piece_pattern,
    },
    model::InstrumentId,
    time::{PPQ, Tick},
};
use std::collections::{HashMap, HashSet};

pub(super) const BEAT_EPS: f64 = 1.0 / (PPQ as f64);

/// Filters sorted/unsorted candidate start beats so consecutive placements of a pattern
/// of length `span_beats` never overlap each other.
pub(super) fn space_non_overlapping_beats(beats: &[f64], span_beats: f64) -> Vec<f64> {
    let mut sorted: Vec<f64> = beats
        .iter()
        .copied()
        .filter(|beat| beat.is_finite() && *beat >= 0.0)
        .collect();
    sorted.sort_by(f64::total_cmp);
    let span = span_beats.max(BEAT_EPS);
    let mut kept: Vec<f64> = Vec::with_capacity(sorted.len());
    for beat in sorted {
        if let Some(&last) = kept.last()
            && beat < last + span - BEAT_EPS
        {
            continue;
        }
        kept.push(beat);
    }
    kept
}

#[derive(Clone, Copy)]
struct ClipRange {
    start: f64,
    end: f64,
    id: ClipId,
}

type PiecePatternKey = (usize, InstrumentId, DrumPatternId);

#[derive(Clone, Copy)]
struct LinkedClipSpan {
    id: ClipId,
    track: usize,
    kit: DrumKitId,
    piece: InstrumentId,
    start_beat: f64,
    end_beat: f64,
}

impl Timeline {
    pub(super) fn remove_midi_clips_by_id(&mut self, remove: &HashSet<ClipId>) -> usize {
        if remove.is_empty() {
            return 0;
        }
        let before = self.other_midi_clips.len() + usize::from(self.midi_clip.is_some());
        self.other_midi_clips
            .retain(|clip| !remove.contains(&clip.id));
        if let Some(active) = &self.midi_clip
            && remove.contains(&active.id)
        {
            let active_track = active.track;
            let replacement = self
                .other_midi_clips
                .iter()
                .position(|clip| clip.track == active_track)
                .map(|index| self.other_midi_clips.remove(index))
                .or_else(|| self.other_midi_clips.pop());
            self.midi_clip = replacement;
        }
        self.selected_midi.retain(|id| !remove.contains(id));
        let after = self.other_midi_clips.len() + usize::from(self.midi_clip.is_some());
        before.saturating_sub(after)
    }

    /// Collapses overlapping linked clips that target the exact same `(track, kit, piece, pattern)`,
    /// keeping the earliest clip and removing stacked duplicates.
    pub(in crate::ui) fn prune_overlapping_linked_drum_clips(
        &mut self,
        kit_id: DrumKitId,
        pattern_id: Option<DrumPatternId>,
    ) -> usize {
        let mut groups: HashMap<PiecePatternKey, Vec<ClipRange>> = HashMap::new();
        for clip in self.midi_clip.iter().chain(&self.other_midi_clips) {
            let Some(target) = clip.drum_target else {
                continue;
            };
            if !target.linked || target.kit != kit_id {
                continue;
            }
            if pattern_id.is_some_and(|expected| target.pattern != expected) {
                continue;
            }
            groups
                .entry((clip.track, target.piece, target.pattern))
                .or_default()
                .push(ClipRange {
                    start: clip.start_beat,
                    end: clip.end_beat(),
                    id: clip.id,
                });
        }

        let mut to_remove = HashSet::new();
        for entries in groups.values_mut() {
            if entries.len() < 2 {
                continue;
            }
            entries.sort_by(|a, b| {
                a.start
                    .total_cmp(&b.start)
                    .then_with(|| a.id.value().cmp(&b.id.value()))
            });
            let mut last_end = entries[0].end;
            for entry in &entries[1..] {
                if entry.start < last_end - BEAT_EPS {
                    to_remove.insert(entry.id);
                } else {
                    last_end = entry.end;
                }
            }
        }
        self.remove_midi_clips_by_id(&to_remove)
    }

    pub(super) fn has_overlapping_linked_piece_clip(
        &self,
        track_idx: usize,
        kit_id: DrumKitId,
        piece_id: InstrumentId,
        pattern_id: DrumPatternId,
        beat: f64,
        span_beats: f64,
    ) -> bool {
        let end = beat + span_beats.max(BEAT_EPS);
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
                    && ((clip.start_beat - beat).abs() < BEAT_EPS
                        || (clip.start_beat < end - BEAT_EPS && clip.end_beat() > beat + BEAT_EPS))
            })
    }

    /// Refreshes all linked clips for `pattern` without allowing a longer pattern to expand
    /// back-to-back clips into overlaps, then collapses any pre-existing overlapping duplicates.
    pub(super) fn refresh_drum_links_preserving_spacing(
        &mut self,
        session: &DrumSession,
        pattern: DrumPatternId,
    ) -> Result<usize, String> {
        let old_spans: Vec<LinkedClipSpan> = self
            .midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter_map(|clip| {
                let target = clip.drum_target?;
                (target.linked && target.pattern == pattern).then_some(LinkedClipSpan {
                    id: clip.id,
                    track: clip.track,
                    kit: target.kit,
                    piece: target.piece,
                    start_beat: clip.start_beat,
                    end_beat: clip.end_beat(),
                })
            })
            .collect();

        for clip in self.midi_clip.iter_mut().chain(&mut self.other_midi_clips) {
            let Some(target) = clip.drum_target else {
                continue;
            };
            if !target.linked || target.pattern != pattern {
                continue;
            }
            clip.refresh_drum_link(session)?;
            let Some(old) = old_spans.iter().find(|entry| entry.id == clip.id) else {
                continue;
            };
            let next_start = old_spans
                .iter()
                .filter(|other| {
                    other.id != old.id
                        && other.track == old.track
                        && other.kit == old.kit
                        && other.piece == old.piece
                        && other.start_beat >= old.end_beat - BEAT_EPS
                })
                .map(|other| other.start_beat)
                .min_by(f64::total_cmp);
            if let Some(next_start) = next_start
                && next_start < clip.start_beat + clip.duration_beats() - BEAT_EPS
            {
                clip.trim_len = Some((next_start - clip.start_beat).max(BEAT_EPS));
            }
        }
        Ok(self.prune_overlapping_linked_drum_clips(session.kit.id, Some(pattern)))
    }

    pub(super) fn earliest_linked_drum_beat(&self, kit_id: DrumKitId) -> Option<f64> {
        self.midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter(|clip| {
                clip.drum_target
                    .is_some_and(|target| target.linked && target.kit == kit_id)
            })
            .map(|clip| clip.start_beat)
            .min_by(f64::total_cmp)
    }

    /// Finds the earliest beat >= `requested` where a drum placement of length `span_beats`
    /// will not overlap any existing linked drum clip for `kit_id` (and optional `pattern_id`).
    pub(super) fn next_non_overlapping_drum_origin(
        &self,
        kit_id: DrumKitId,
        pattern_filter: Option<DrumPatternId>,
        requested: f64,
        span_beats: f64,
    ) -> f64 {
        let mut occupied: Vec<(f64, f64)> = self
            .midi_clip
            .iter()
            .chain(&self.other_midi_clips)
            .filter(|clip| {
                clip.drum_target.is_some_and(|target| {
                    target.linked
                        && target.kit == kit_id
                        && pattern_filter.is_none_or(|expected| target.pattern == expected)
                })
            })
            .map(|clip| (clip.start_beat, clip.end_beat()))
            .collect();
        occupied.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut origin = requested.max(0.0);
        let span = span_beats.max(BEAT_EPS);
        loop {
            let Some(&(_, end)) = occupied
                .iter()
                .find(|&&(start, end)| start < origin + span - BEAT_EPS && end > origin + BEAT_EPS)
            else {
                return origin;
            };
            origin = end.max(origin + BEAT_EPS);
        }
    }
}

fn active_pieces_for_song(session: &DrumSession) -> HashSet<InstrumentId> {
    let mut active = HashSet::new();
    for cell in &session.song {
        if let Some(pattern) = session.pattern(cell.pattern) {
            for note in pattern.notes.notes() {
                active.insert(note.instrument);
            }
        }
    }
    active
}

fn build_non_overlapping_song_clips(
    session: &DrumSession,
    target_tracks: &[(usize, InstrumentId, String)],
    occurrences: &[DrumSongCell],
    origin: f64,
) -> Result<Vec<MidiClip>, String> {
    let mut sorted = occurrences.to_vec();
    sorted.sort_by_key(|cell| cell.at.0);

    let mut clips: Vec<MidiClip> = Vec::new();
    let mut last_on_track: HashMap<usize, usize> = HashMap::new();

    for cell in &sorted {
        let source = session
            .pattern(cell.pattern)
            .ok_or("Song pattern does not exist")?;
        let beat = (origin + cell.at.0 as f64 / PPQ as f64).max(0.0);
        let swung = source.swung_notes()?;
        let pattern_pieces: HashSet<InstrumentId> =
            swung.notes().iter().map(|note| note.instrument).collect();

        for (track_idx, piece_id, piece_name) in target_tracks {
            if !pattern_pieces.is_empty() && !pattern_pieces.contains(piece_id) {
                continue;
            }
            if let Some(&prev_idx) = last_on_track.get(track_idx) {
                let prev = &mut clips[prev_idx];
                let same_pattern = prev
                    .drum_target
                    .is_some_and(|target| target.pattern == source.id);
                if same_pattern && beat < prev.end_beat() - BEAT_EPS {
                    continue;
                }
                if (beat - prev.start_beat).abs() < BEAT_EPS {
                    continue;
                }
                if beat < prev.end_beat() - BEAT_EPS {
                    prev.trim_len = Some((beat - prev.start_beat).max(BEAT_EPS));
                }
            }

            let mut clip = MidiClip::new(
                format!("{} · {piece_name}", source.name),
                *track_idx,
                beat,
                piece_pattern(&swung, *piece_id)?,
            );
            clip.drum_target = Some(DrumClipTarget {
                kit: session.kit.id,
                piece: *piece_id,
                pattern: source.id,
                linked: true,
            });
            let idx = clips.len();
            clips.push(clip);
            last_on_track.insert(*track_idx, idx);
        }
    }
    Ok(clips)
}

impl DawApp {
    /// Idempotently reconciles `DrumPlaybackSource::Song` with linked Arrangement drum clips:
    /// reuses existing pure-drum tracks and replaces linked clips cleanly without stacking duplicates.
    pub(super) fn sync_drum_song_with_arrangement(&mut self) -> Result<(usize, usize), String> {
        if self.pattern_editor.session.kit.pieces.is_empty() {
            return Err("Add a sample to Drums before syncing to Arrangement".into());
        }
        if self.pattern_editor.session.song.is_empty() {
            return Err("Add a pattern to Song before syncing to Arrangement".into());
        }
        self.detach_non_drum_clip_targets();

        let kit_id = self.pattern_editor.session.kit.id;
        let origin = self
            .timeline
            .earliest_linked_drum_beat(kit_id)
            .unwrap_or_else(|| self.timeline.edit_beat().max(0.0));
        let active_pieces = active_pieces_for_song(&self.pattern_editor.session);

        let mut tracks = self.tracks.clone();
        let mut used_tracks = HashSet::new();
        let target_tracks: Vec<_> = self
            .pattern_editor
            .session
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

        let new_clips = build_non_overlapping_song_clips(
            &self.pattern_editor.session,
            &target_tracks,
            &self.pattern_editor.session.song,
            origin,
        )?;
        let existing_linked: HashSet<ClipId> = self
            .timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .filter(|clip| {
                clip.drum_target
                    .is_some_and(|target| target.linked && target.kit == kit_id)
            })
            .map(|clip| clip.id)
            .collect();
        let total_clips =
            self.timeline.other_midi_clips.len() + usize::from(self.timeline.midi_clip.is_some());
        let kept_clips = total_clips.saturating_sub(existing_linked.len());
        if new_clips.len().saturating_add(kept_clips) > 4096 {
            return Err("Arrangement supports up to 4096 MIDI clips".into());
        }

        let replaced = self.timeline.remove_midi_clips_by_id(&existing_linked);
        self.commit_appended_drum_tracks(tracks);
        let created = new_clips.len();
        for clip in new_clips {
            self.timeline.insert_midi_clip(clip);
        }
        if let Some((first_track, _, _)) = target_tracks.first()
            && self.center_view == CenterView::Arrangement
        {
            self.select_track(*first_track, false, false);
        }
        self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        self.publish_drum_edit();
        self.publish_clip_edit();
        self.refresh_project_dirty();
        Ok((created, replaced.saturating_sub(created)))
    }

    pub(super) fn place_drum_clips(&mut self) -> Result<(usize, bool), String> {
        let session = &self.pattern_editor.session;
        if session.kit.pieces.is_empty() {
            return Err("Add a sample to the sequencer before sending it".into());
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
        let active_pieces: HashSet<InstrumentId> = occurrences
            .iter()
            .filter_map(|cell| session.pattern(cell.pattern))
            .flat_map(|pattern| pattern.notes.notes().iter().map(|note| note.instrument))
            .collect();
        let mut tracks = self.tracks.clone();
        let mut used_tracks = HashSet::new();
        let piece_tracks: Vec<_> = session
            .kit
            .pieces
            .iter()
            .filter(|piece| active_pieces.is_empty() || active_pieces.contains(&piece.id))
            .map(|piece| {
                let track = self.timeline.resolve_drum_piece_track(
                    &mut tracks,
                    &mut used_tracks,
                    session.kit.id,
                    piece.id,
                    &piece.name,
                );
                (track, piece.id, piece.name.clone())
            })
            .collect();
        if tracks.len() > 256 {
            return Err("Arrangement supports up to 256 tracks".into());
        }
        let total_span = occurrences
            .iter()
            .filter_map(|cell| {
                session
                    .pattern(cell.pattern)
                    .map(|p| (cell.at.0 + p.notes.length().0) as f64 / PPQ as f64)
            })
            .fold(BEAT_EPS, f64::max);
        let requested = self.timeline.edit_beat().max(0.0);
        let pattern_filter = (session.source != DrumPlaybackSource::Song).then_some(session.active);
        let origin = self.timeline.next_non_overlapping_drum_origin(
            session.kit.id,
            pattern_filter,
            requested,
            total_span,
        );
        let shifted = (origin - requested).abs() >= BEAT_EPS;
        let clips = build_non_overlapping_song_clips(session, &piece_tracks, &occurrences, origin)?;
        let count = clips.len();
        let existing_clips =
            self.timeline.other_midi_clips.len() + usize::from(self.timeline.midi_clip.is_some());
        if count.saturating_add(existing_clips) > 4096 {
            return Err("Arrangement supports up to 4096 MIDI clips".into());
        }
        self.commit_appended_drum_tracks(tracks);
        for clip in clips {
            self.timeline.insert_midi_clip(clip);
        }
        self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        self.publish_drum_edit();
        self.publish_clip_edit();
        self.refresh_project_dirty();
        Ok((count, shifted))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        drums::{DrumMix, DrumPiece, OffsetMode},
        model::{NoteEvent, NoteId, Pattern},
    };

    fn make_session_with_piece(piece_id: InstrumentId, pattern_bars: i64) -> DrumSession {
        let mut session = DrumSession::default();
        session.kit.pieces.push(DrumPiece {
            id: piece_id,
            name: "!! hh 6".into(),
            layers: Vec::new(),
            sampler: Default::default(),
            choke_group: None,
            mix: DrumMix::default(),
            timing_offset: 0,
            timing_mode: OffsetMode::Fixed,
        });
        let length = Tick(pattern_bars * 4 * PPQ);
        let notes = vec![NoteEvent {
            id: NoteId(1),
            instrument: piece_id,
            start: Tick(0),
            duration: Tick(PPQ / 4),
            pitch: 42,
            velocity: 100,
            expression: Default::default(),
            pitch_curve: Default::default(),
        }];
        session.patterns[0].notes = Pattern::restore(length, notes).unwrap();
        session
    }

    fn linked_clip(
        track: usize,
        start_beat: f64,
        bars: i64,
        kit: DrumKitId,
        piece: InstrumentId,
        pattern: DrumPatternId,
    ) -> MidiClip {
        let pat = Pattern::new(Tick(bars * 4 * PPQ)).unwrap();
        let mut clip = MidiClip::new("Pattern 1 · !! hh 6", track, start_beat, pat);
        clip.drum_target = Some(DrumClipTarget {
            kit,
            piece,
            pattern,
            linked: true,
        });
        clip
    }

    #[test]
    fn space_non_overlapping_beats_collapses_stair_stepped_copies() {
        let beats = [4.0, 8.0, 12.0, 16.0, 20.0, 24.0, 28.0, 32.0, 36.0];
        assert_eq!(space_non_overlapping_beats(&beats, 64.0), vec![4.0]);
        assert_eq!(
            space_non_overlapping_beats(&beats, 4.0),
            beats.to_vec(),
            "back-to-back 1-bar clips must stay intact"
        );
        assert_eq!(
            space_non_overlapping_beats(&beats, 16.0),
            vec![4.0, 20.0, 36.0]
        );
    }

    #[test]
    fn prune_overlapping_linked_drum_clips_collapses_nine_stacked_copies_to_one() {
        let mut timeline = Timeline::new(64.0);
        let kit = DrumKitId(1);
        let piece = InstrumentId(5);
        let pattern = DrumPatternId(1);
        for bar in 1..=9 {
            timeline.insert_midi_clip(linked_clip(1, (bar * 4) as f64, 16, kit, piece, pattern));
        }

        let pruned = timeline.prune_overlapping_linked_drum_clips(kit, Some(pattern));
        assert_eq!(pruned, 8);
        let remaining: Vec<_> = timeline
            .midi_clip
            .iter()
            .chain(&timeline.other_midi_clips)
            .collect();
        assert_eq!(remaining.len(), 1);
        assert!((remaining[0].start_beat - 4.0).abs() < 1e-6);
    }

    #[test]
    fn refresh_drum_links_preserves_back_to_back_spacing_when_pattern_grows() {
        let piece = InstrumentId(5);
        let mut session = make_session_with_piece(piece, 4);
        let kit = session.kit.id;
        let pattern = session.active;
        let mut timeline = Timeline::new(64.0);
        // Three non-overlapping 1-bar clips at bars 2, 3, 4.
        for bar in 1..=3 {
            timeline.insert_midi_clip(linked_clip(0, (bar * 4) as f64, 1, kit, piece, pattern));
        }

        // Pattern grows to 4 bars: first two clips must trim to 1 bar instead of overlapping.
        let pruned = timeline
            .refresh_drum_links_preserving_spacing(&session, pattern)
            .unwrap();
        assert_eq!(pruned, 0);
        let mut clips: Vec<_> = timeline
            .midi_clip
            .iter()
            .chain(&timeline.other_midi_clips)
            .collect();
        clips.sort_by(|a, b| a.start_beat.total_cmp(&b.start_beat));
        assert_eq!(clips.len(), 3);
        assert!((clips[0].end_beat() - 8.0).abs() < 1e-6);
        assert!((clips[1].end_beat() - 12.0).abs() < 1e-6);
        assert!((clips[2].end_beat() - 28.0).abs() < 1e-6);

        // Even if the pattern refreshes again, nothing duplicates or overlaps.
        session.patterns[0].name = "Pattern 1".into();
        let pruned_again = timeline
            .refresh_drum_links_preserving_spacing(&session, pattern)
            .unwrap();
        assert_eq!(pruned_again, 0);
    }

    #[test]
    fn next_non_overlapping_origin_skips_occupied_drum_span() {
        let mut timeline = Timeline::new(64.0);
        let kit = DrumKitId(1);
        let piece = InstrumentId(5);
        let pattern = DrumPatternId(1);
        timeline.insert_midi_clip(linked_clip(0, 4.0, 4, kit, piece, pattern));

        assert!(
            (timeline.next_non_overlapping_drum_origin(kit, Some(pattern), 4.0, 16.0) - 20.0).abs()
                < 1e-6
        );
        assert!(
            (timeline.next_non_overlapping_drum_origin(kit, Some(pattern), 8.0, 16.0) - 20.0).abs()
                < 1e-6
        );
        assert!(
            (timeline.next_non_overlapping_drum_origin(kit, Some(pattern), 24.0, 16.0) - 24.0)
                .abs()
                < 1e-6
        );
    }
}
