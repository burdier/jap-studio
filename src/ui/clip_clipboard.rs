//! Clipboard, duplicate, multi-delete, and split-to-new-track for Audio and MIDI clips.
#![deny(clippy::type_complexity)]
#![deny(clippy::fn_params_excessive_bools)]
#![warn(clippy::too_many_lines)]
mod duplicate;

use super::{
    DawApp,
    timeline::{
        DragKind, Timeline,
        automation_follow::{
            TrackAutomationSlice, copy_track_automation_range, delete_track_automation_range,
            paste_track_automation_range,
        },
    },
};
use elevate::musical::{
    clip::ClipId,
    track::{TrackEdit, TrackId, edit_tracks},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtractScope {
    GroupedOnly,
    AnySource,
}

impl Timeline {
    /// The cursor and active slot can point at the other half of a split.
    /// Never promote either one to an implicit addition to an explicit selection.
    pub(in crate::ui) fn arrangement_edit_selection(
        &self,
        cursor_row: usize,
    ) -> (Vec<ClipId>, Vec<ClipId>) {
        if let Some(id) = self.single_focused_audio(cursor_row) {
            return (vec![id], Vec::new());
        }
        (self.selected_audio.clone(), self.selected_midi.clone())
    }

    /// Active slots are refilled for playback. That does not select the
    /// surviving sibling for a second Delete, even if it was focused earlier.
    fn remove_clip_selection(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) -> Result<usize, &'static str> {
        let mut removed = if midi_ids.is_empty() {
            0
        } else {
            self.delete_selected_midi(midi_ids)?
        };
        if !audio_ids.is_empty() {
            removed += self.remove_unlocked_audio_clips(audio_ids);
        }
        if removed > 0 {
            self.clear_pointer_selection();
        }
        Ok(removed)
    }
}

impl DawApp {
    /// Copy and duplicate can fall back to the cursor. Delete never does.
    fn arrangement_selection_or_cursor(&mut self) -> (Vec<ClipId>, Vec<ClipId>) {
        let (mut audio_ids, mut midi_ids) =
            self.timeline.arrangement_edit_selection(self.cursor_row);
        if audio_ids.is_empty() && midi_ids.is_empty() {
            match self.clip_kind_at_cursor() {
                Some(DragKind::Audio) => {
                    if let Some(c) = self.timeline.active_audio() {
                        audio_ids.push(c.id);
                    }
                }
                Some(DragKind::Midi) => {
                    if let Some(c) = &self.timeline.midi_clip {
                        midi_ids.push(c.id);
                    }
                }
                None => {}
            }
        }
        (audio_ids, midi_ids)
    }

    pub(in crate::ui) fn selection_is_locked(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) -> bool {
        selection_has_locked(
            self.timeline
                .midi_clips()
                .filter(|c| midi_ids.contains(&c.id))
                .map(|c| c.props.locked),
            self.timeline
                .audio_clips()
                .filter(|c| audio_ids.contains(&c.id))
                .map(|c| c.props.locked),
        )
    }

    fn insert_clip_copies(
        &mut self,
        audio_copies: Vec<crate::audio::AudioClip>,
        midi_copies: Vec<elevate::musical::clip::MidiClip>,
        history_label: &str,
    ) -> usize {
        let total = audio_copies.len() + midi_copies.len();
        if total == 0 {
            return 0;
        }
        let mut new_audio_ids = Vec::with_capacity(audio_copies.len());
        for copy in audio_copies {
            new_audio_ids.push(copy.id);
            self.timeline.insert_audio_clip(copy);
        }
        if !midi_copies.is_empty() {
            self.timeline.insert_midi_batch(midi_copies);
            self.reconcile_arrangement_midi_focus();
        } else {
            self.timeline.selected_midi.clear();
        }
        self.timeline.selected_audio = new_audio_ids;
        self.timeline.overlap.clear_selection();
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.commit_history_now(history_label);
        total
    }

    /// Copies or cuts the entire active selection (MIDI, Audio, or mixed).
    pub(in crate::ui) fn copy_arrangement_selection(&mut self, cut: bool) {
        let (audio_ids, midi_ids) = if cut {
            self.timeline.arrangement_edit_selection(self.cursor_row)
        } else {
            self.arrangement_selection_or_cursor()
        };
        if audio_ids.is_empty() && midi_ids.is_empty() {
            return;
        }
        let midi_board: Vec<_> = self
            .timeline
            .midi_clips()
            .filter(|clip| midi_ids.contains(&clip.id))
            .filter_map(|clip| {
                self.tracks
                    .get(clip.track)
                    .map(|track| (track.id, clip.clone()))
            })
            .collect();
        let audio_board: Vec<_> = self
            .timeline
            .audio_clips()
            .filter(|clip| audio_ids.contains(&clip.id))
            .filter_map(|clip| {
                self.tracks
                    .get(clip.track)
                    .map(|track| (track.id, clip.clone()))
            })
            .collect();
        let total = midi_board.len() + audio_board.len();
        if total == 0 {
            return;
        }
        let auto_board = if self.timeline.automation_follow_clips {
            let bpm = self.timeline.tempo.bpm();
            let first_beat = midi_board
                .iter()
                .map(|(_, c)| c.start_beat)
                .chain(audio_board.iter().map(|(_, c)| c.start_beat))
                .reduce(f64::min)
                .unwrap_or(0.0);
            midi_board
                .iter()
                .map(|(tid, c)| (*tid, c.start_beat, c.end_beat()))
                .chain(
                    audio_board
                        .iter()
                        .map(|(tid, c)| (*tid, c.start_beat, c.end_beat(bpm))),
                )
                .filter_map(|(track_id, start, end)| {
                    let lanes = copy_track_automation_range(
                        &self.timeline.automation,
                        track_id,
                        start,
                        end,
                    );
                    (!lanes.is_empty()).then_some(TrackAutomationSlice {
                        track_id,
                        relative_start: (start - first_beat).max(0.0),
                        span_beats: (end - start).max(0.0),
                        lanes,
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        if cut && !self.delete_clip_ids(&audio_ids, &midi_ids, "Cut clips") {
            return;
        }
        self.timeline.midi_clipboard = midi_board;
        self.timeline.audio_clipboard = audio_board;
        self.timeline.automation_clipboard = auto_board;
        self.status_message = format!(
            "{total} {} {}",
            if total == 1 { "clip" } else { "clips" },
            if cut { "cut" } else { "copied" }
        );
    }

    /// Pastes Audio and/or MIDI clips from the clipboard at the cursor, preserving relative spacing.
    pub(in crate::ui) fn paste_arrangement_selection(&mut self) {
        let first = self
            .timeline
            .midi_clipboard
            .iter()
            .map(|(_, c)| c.start_beat)
            .chain(
                self.timeline
                    .audio_clipboard
                    .iter()
                    .map(|(_, c)| c.start_beat),
            )
            .reduce(f64::min);
        let Some(first) = first else {
            return;
        };
        let fallback_track = self
            .track_accepts_clips(self.cursor_row)
            .then_some(self.cursor_row);
        let mut used_fallback = false;
        let beat = self.timeline.edit_beat();
        let midi_copies = self
            .timeline
            .midi_clipboard
            .iter()
            .map(|(track, clip)| {
                let (dest, fb) = plan_paste_target(&self.tracks, *track, fallback_track)?;
                used_fallback |= fb;
                let mut copy = clip.duplicate();
                copy.track = dest;
                copy.clear_non_drum_target(&self.tracks);
                if self.tracks[dest].id != *track {
                    let mut remap_pattern = false;
                    if let Some(target) = &mut copy.drum_target {
                        target.linked = false;
                        if let Some(dest_piece) = self.linked_drum_piece_for_track(dest)
                            && target.piece != dest_piece
                        {
                            target.piece = dest_piece;
                            remap_pattern = true;
                        }
                    }
                    if remap_pattern {
                        let pattern = copy.pattern.clone();
                        copy.replace_pattern(pattern);
                    }
                }
                copy.start_beat = pasted_clip_start(beat, first, clip.start_beat);
                Some(copy)
            })
            .collect::<Option<Vec<_>>>();
        let audio_copies = Timeline::duplicate_audio_group(
            self.timeline.audio_clipboard.iter().map(|(_, clip)| clip),
        )
        .into_iter()
        .zip(&self.timeline.audio_clipboard)
        .map(|((_, mut copy), (track, clip))| {
            let (dest, fb) = plan_paste_target(&self.tracks, *track, fallback_track)?;
            used_fallback |= fb;
            copy.track = dest;
            copy.start_beat = pasted_clip_start(beat, first, clip.start_beat);
            Some(copy)
        })
        .collect::<Option<Vec<_>>>();
        let (Some(midi_copies), Some(audio_copies)) = (midi_copies, audio_copies) else {
            self.status_message = self.tr("clip.paste_missing_track").into();
            return;
        };
        let total = self.insert_clip_copies(audio_copies, midi_copies, "Paste clips");
        if total == 0 {
            return;
        }
        if self.timeline.automation_follow_clips && !self.timeline.automation_clipboard.is_empty() {
            let slices = self.timeline.automation_clipboard.clone();
            let base = beat.max(0.0);
            for slice in &slices {
                if let Some((dest_idx, _)) =
                    plan_paste_target(&self.tracks, slice.track_id, fallback_track)
                    && let Some(dest_id) = self.tracks.get(dest_idx).map(|t| t.id)
                {
                    paste_track_automation_range(
                        &mut self.timeline.automation,
                        dest_id,
                        base + slice.relative_start,
                        slice.span_beats,
                        &slice.lanes,
                    );
                }
            }
            self.publish_all_automation();
            self.commit_history_now("Paste clips");
        }
        let unit = if total == 1 { "clip" } else { "clips" };
        self.status_message = if used_fallback {
            let track_name = fallback_track
                .and_then(|idx| self.tracks.get(idx))
                .map_or("active track", |t| t.name.as_ref())
                .to_string();
            self.tr_fmt(
                "clip.pasted_fallback",
                &[
                    ("count", &total.to_string()),
                    ("unit", unit),
                    ("track", &track_name),
                ],
            )
        } else {
            self.tr_fmt(
                "clip.pasted_count",
                &[("count", &total.to_string()), ("unit", unit)],
            )
        };
    }

    /// Duplicates the entire active selection (MIDI, Audio, or mixed) in the first free space after it.
    pub(in crate::ui) fn duplicate_arrangement_selection(&mut self) {
        let (audio_ids, midi_ids) = self.arrangement_selection_or_cursor();
        self.duplicate_clip_ids(&audio_ids, &midi_ids);
    }

    pub(in crate::ui) fn delete_marked_clips(&mut self) {
        if !self.delete_arrangement_selection() {
            self.status_message = "Select a clip to delete".into();
        }
    }

    /// Deletes all selected clips (MIDI, Audio, or mixed), respecting locks.
    pub(in crate::ui) fn delete_arrangement_selection(&mut self) -> bool {
        let (audio_ids, midi_ids) = self.timeline.arrangement_edit_selection(self.cursor_row);
        if audio_ids.is_empty() && midi_ids.is_empty() {
            return false;
        }
        // Even a stale or locked clip target owns this keystroke. Never fall
        // through to a track operation when the requested clip cannot be deleted.
        self.delete_clip_ids(&audio_ids, &midi_ids, "Delete clips");
        true
    }

    /// Deletes all specified clips (MIDI, Audio, or mixed), respecting locks.
    fn delete_clip_ids(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        history_label: &'static str,
    ) -> bool {
        self.timeline.keyboard_track_target = None;
        let total_selected = audio_ids.len() + midi_ids.len();
        if self.selection_is_locked(audio_ids, midi_ids) {
            self.status_message = self
                .tr(if total_selected > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return false;
        }
        let delete_ranges: Vec<_> = if self.timeline.automation_follow_clips {
            let bpm = self.timeline.tempo.bpm();
            self.timeline
                .midi_clips()
                .filter(|c| midi_ids.contains(&c.id) && !c.props.locked)
                .filter_map(|c| Some((self.tracks.get(c.track)?.id, c.start_beat, c.end_beat())))
                .chain(
                    self.timeline
                        .audio_clips()
                        .filter(|c| audio_ids.contains(&c.id) && !c.props.locked)
                        .filter_map(|c| {
                            Some((self.tracks.get(c.track)?.id, c.start_beat, c.end_beat(bpm)))
                        }),
                )
                .collect()
        } else {
            Vec::new()
        };
        self.remember_clip_selection();
        let removed = match self.timeline.remove_clip_selection(audio_ids, midi_ids) {
            Ok(removed) => removed,
            Err(error) => {
                self.status_message = error.into();
                return false;
            }
        };
        if removed > 0 {
            if !midi_ids.is_empty() {
                self.reconcile_arrangement_midi_focus();
            }
            for (tid, s, e) in delete_ranges {
                delete_track_automation_range(&mut self.timeline.automation, tid, s, e);
            }
            if self.timeline.automation_follow_clips {
                self.publish_all_automation();
            }
            self.timeline.mark_history_dirty();
            self.publish_clip_edit();
            self.commit_history_now(history_label);
            self.status_message = if removed == 1 && !audio_ids.is_empty() && midi_ids.is_empty() {
                self.tr("clip.audio_deleted").into()
            } else {
                format!(
                    "{removed} {} deleted",
                    if removed == 1 { "clip" } else { "clips" }
                )
            };
        }
        removed > 0
    }

    /// Extracts clips living inside a Group onto new root tracks.
    pub(in crate::ui) fn extract_clips_from_group(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) {
        self.extract_to_new_track(audio_ids, midi_ids, ExtractScope::GroupedOnly);
    }

    /// Separates the given clips (including Z-layers or last track) onto new root tracks.
    pub(in crate::ui) fn separate_clips_to_new_track(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) {
        self.extract_to_new_track(audio_ids, midi_ids, ExtractScope::AnySource);
    }

    fn extract_to_new_track(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        scope: ExtractScope,
    ) {
        let clip_tracks = self
            .timeline
            .audio_clips()
            .filter(|c| audio_ids.contains(&c.id) && !c.props.locked)
            .map(|c| c.track)
            .chain(
                self.timeline
                    .midi_clips()
                    .filter(|c| midi_ids.contains(&c.id) && !c.props.locked)
                    .map(|c| c.track),
            );
        let sources = collect_extraction_sources(&self.tracks, clip_tracks, scope);
        if sources.is_empty() {
            return;
        }
        let mut new_track_ids = Vec::with_capacity(sources.len());
        let mut extracted_count = 0usize;
        for src_id in sources {
            if let Some((new_id, moved)) =
                self.move_clips_to_new_track_beside(src_id, audio_ids, midi_ids)
            {
                new_track_ids.push(new_id);
                extracted_count += moved;
            }
        }
        self.report_clip_extraction(new_track_ids, extracted_count, scope);
    }

    fn move_clips_to_new_track_beside(
        &mut self,
        src_id: TrackId,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) -> Option<(TrackId, usize)> {
        let src_index = self.tracks.iter().position(|t| t.id == src_id)?;
        let (tracks, sources) =
            edit_tracks(&self.tracks, &[src_id], TrackEdit::Insert, src_index).ok()?;
        let new_index = sources.iter().position(Option::is_none)?;
        let new_id = tracks[new_index].id;
        let levels = sources
            .iter()
            .map(|source| source.map_or(75, |i| self.track_levels[i]))
            .collect();
        let pans = sources
            .iter()
            .map(|source| source.map_or(50, |i| self.track_pans[i]))
            .collect();
        self.commit_track_plan(
            tracks,
            sources,
            levels,
            pans,
            vec![src_id],
            true,
            false,
            None,
        );
        let updated_src = self.tracks.iter().position(|t| t.id == src_id)?;
        let updated_dest = self.tracks.iter().position(|t| t.id == new_id)?;
        let mut moved = 0usize;
        for clip in self
            .timeline
            .audio_clips_mut()
            .filter(|c| audio_ids.contains(&c.id) && !c.props.locked && c.track == updated_src)
        {
            clip.track = updated_dest;
            moved += 1;
        }
        for clip in self
            .timeline
            .midi_clips_mut()
            .filter(|c| midi_ids.contains(&c.id) && !c.props.locked && c.track == updated_src)
        {
            clip.track = updated_dest;
            moved += 1;
        }
        Some((new_id, moved))
    }

    fn report_clip_extraction(
        &mut self,
        new_track_ids: Vec<TrackId>,
        extracted_count: usize,
        scope: ExtractScope,
    ) {
        if extracted_count == 0 {
            return;
        }
        if let Some(&last_id) = new_track_ids.last()
            && let Some(idx) = self.tracks.iter().position(|t| t.id == last_id)
        {
            self.cursor_row = idx;
            self.selected_tracks = new_track_ids;
            self.track_anchor = Some(last_id);
            self.sync_midi_focus();
        }
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.commit_history_now("Separate clips");
        self.status_message = match (scope, extracted_count) {
            (ExtractScope::GroupedOnly, 1) => "Clip extracted from group to a new track".into(),
            (ExtractScope::GroupedOnly, n) => format!("{n} clips extracted from group"),
            (ExtractScope::AnySource, 1) => "Clip separated to a new track".into(),
            (ExtractScope::AnySource, n) => format!("{n} clips separated to new tracks"),
        };
    }

    pub(in crate::ui) fn separate_active_clips_to_new_track(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        if self.selection_is_locked(&audio_ids, &midi_ids) {
            self.status_message = self
                .tr(if audio_ids.len() + midi_ids.len() > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return;
        }
        self.separate_clips_to_new_track(&audio_ids, &midi_ids);
    }
}

fn collect_extraction_sources(
    tracks: &[elevate::musical::track::Track],
    clip_tracks: impl Iterator<Item = usize>,
    scope: ExtractScope,
) -> Vec<TrackId> {
    let mut sources = Vec::new();
    for track_idx in clip_tracks {
        let Some(track) = tracks.get(track_idx) else {
            continue;
        };
        if scope == ExtractScope::GroupedOnly && track.parent.is_none() {
            continue;
        }
        if !sources.contains(&track.id) {
            sources.push(track.id);
        }
    }
    sources
}

fn selection_has_locked(
    mut midi_locked: impl Iterator<Item = bool>,
    mut audio_locked: impl Iterator<Item = bool>,
) -> bool {
    midi_locked.any(|locked| locked) || audio_locked.any(|locked| locked)
}

fn plan_paste_target(
    tracks: &[elevate::musical::track::Track],
    source: TrackId,
    fallback: Option<usize>,
) -> Option<(usize, bool)> {
    if let Some(idx) = tracks
        .iter()
        .position(|entry| entry.id == source && entry.accepts_clips())
    {
        return Some((idx, false));
    }
    fallback.map(|idx| (idx, true))
}

fn pasted_clip_start(paste_beat: f64, first_beat: f64, clip_start: f64) -> f64 {
    paste_beat.max(0.0) + (clip_start - first_beat).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioClip, AudioFile};
    use elevate::musical::{
        clip::{ClipProps, MidiClip},
        model::Pattern,
        time::Tick,
        track::{Track, TrackKind},
    };
    use std::sync::Arc;

    fn dummy_audio_clip(track: usize, start_beat: f64, locked: bool) -> AudioClip {
        let mut props = ClipProps::default();
        props.locked = locked;
        AudioClip {
            processing: Default::default(),
            id: ClipId::fresh(),
            name: "Audio".into(),
            file: Arc::new(AudioFile {
                name: "Audio".into(),
                source_path: None,
                sample_rate: 48_000,
                frames: vec![[0.0; 2]; 24_000],
                peaks: Vec::new(),
                max_peak: 0.0,
            }),
            source_path_override: None,
            track,
            start_beat,
            props,
            trim_start: 0.0,
            trim_len: None,
        }
    }

    fn dummy_midi_clip(track: usize, start_beat: f64, locked: bool) -> MidiClip {
        let mut clip = MidiClip::new("MIDI", track, start_beat, Pattern::new(Tick(1920)).unwrap());
        clip.props.locked = locked;
        clip
    }

    #[test]
    fn delete_split_audio_respects_the_marked_half_even_when_the_other_is_active() {
        for delete_left in [true, false] {
            let mut timeline = Timeline::new(32.0);
            let clip = dummy_audio_clip(0, 0.0, false);
            let split = clip.end_beat(timeline.tempo.bpm()) / 2.0;
            let left = clip.id;
            timeline.insert_audio_clip(clip);
            assert!(timeline.split_clip(DragKind::Audio, split));
            let right = timeline.audio_clips().find(|c| c.id != left).unwrap().id;
            let (delete, keep) = if delete_left {
                (left, right)
            } else {
                (right, left)
            };
            assert!(timeline.activate_audio_clip_by_id(keep, true));
            timeline.selected_audio = vec![delete];
            let (audio, midi) = timeline.arrangement_edit_selection(0);
            assert_eq!(timeline.remove_clip_selection(&audio, &midi), Ok(1));
            let survivor = timeline.active_audio().unwrap();
            assert_eq!(survivor.id, keep);
            assert_eq!(survivor.start_beat, if delete_left { split } else { 0.0 });
            assert_eq!(timeline.arrangement_edit_selection(0), (vec![], vec![]));
        }
    }

    #[test]
    fn delete_midi_does_not_pick_up_the_sibling_or_stale_audio_focus() {
        let mut timeline = Timeline::new(32.0);
        let clip = dummy_midi_clip(0, 0.0, false);
        let left = clip.id;
        timeline.insert_midi_clip(clip);
        assert!(timeline.split_clip(DragKind::Midi, 1.0));
        let right = timeline.midi_clips().find(|c| c.id != left).unwrap().id;
        timeline.focus_midi_clip(right);
        timeline.insert_audio_clip(dummy_audio_clip(0, 0.0, false));
        timeline.selected_midi = vec![left];
        let (audio, midi) = timeline.arrangement_edit_selection(0);
        assert_eq!(timeline.remove_clip_selection(&audio, &midi), Ok(1));
        assert_eq!(timeline.audio_clip_count(), 1);
        assert_eq!(
            timeline.midi_clips().map(|c| c.id).collect::<Vec<_>>(),
            vec![right]
        );
        assert_eq!(timeline.arrangement_edit_selection(0), (vec![], vec![]));
    }

    #[test]
    fn delete_mixed_selection_retains_only_unmarked_clips_and_disarms_focus() {
        let mut timeline = Timeline::new(32.0);
        let first = dummy_audio_clip(0, 0.0, false);
        let midi = dummy_midi_clip(1, 0.0, false);
        let keep = dummy_audio_clip(0, 2.0, false);
        let survivor = keep.id;
        timeline.selected_audio = vec![first.id];
        timeline.insert_audio_clip(first);
        timeline.insert_midi_clip(midi);
        timeline.insert_audio_clip(keep);
        let (audio, midi) = timeline.arrangement_edit_selection(0);
        assert_eq!(timeline.remove_clip_selection(&audio, &midi), Ok(2));
        assert_eq!(timeline.active_audio().unwrap().id, survivor);
        assert_eq!(timeline.midi_clips().count(), 0);
        assert_eq!(timeline.arrangement_edit_selection(0), (vec![], vec![]));
    }

    #[test]
    fn locked_clips_block_cut_duplicate_and_delete_checks() {
        let unlocked_midi = dummy_midi_clip(0, 0.0, false);
        let locked_audio = dummy_audio_clip(1, 2.0, true);
        assert!(selection_has_locked(
            [unlocked_midi.props.locked].into_iter(),
            [locked_audio.props.locked].into_iter(),
        ));
        assert!(!selection_has_locked(
            [false, false].into_iter(),
            [false].into_iter(),
        ));
    }

    #[test]
    fn mixed_audio_and_midi_paste_preserves_spacing_near_beat_zero() {
        let tracks = vec![
            Track::new("Audio 1", TrackKind::Audio),
            Track::new("Synth 1", TrackKind::Synth),
        ];
        let audio = dummy_audio_clip(0, 4.0, false);
        let midi = dummy_midi_clip(1, 7.5, false);
        let first = audio.start_beat.min(midi.start_beat);

        // Pasting near or before beat 0 does not squash relative spacing (3.5 beats).
        let audio_start = pasted_clip_start(-1.0, first, audio.start_beat);
        let midi_start = pasted_clip_start(-1.0, first, midi.start_beat);
        assert_eq!(audio_start, 0.0);
        assert!((midi_start - 3.5).abs() < 1e-9);

        let dest_a = plan_paste_target(&tracks, tracks[0].id, Some(1)).unwrap();
        let dest_m = plan_paste_target(&tracks, tracks[1].id, Some(0)).unwrap();
        assert_eq!(dest_a, (0, false));
        assert_eq!(dest_m, (1, false));
    }

    #[test]
    fn paste_target_reports_fallback_or_rejects_invalid_cursor_track() {
        let group = Track::new("Group", TrackKind::Group);
        let synth = Track::new("Synth", TrackKind::Synth);
        let tracks = vec![group, synth];
        let missing = TrackId(999_999);

        // With a valid track under the cursor, explicitly reports fallback usage.
        assert_eq!(
            plan_paste_target(&tracks, missing, Some(1)),
            Some((1, true))
        );
        // Without a source track or valid fallback (e.g., cursor over Group), rejects.
        assert_eq!(plan_paste_target(&tracks, missing, None), None);
    }

    #[test]
    fn repeat_duplicate_skips_audio_and_midi_without_adding_z_layers() {
        use crate::ui::track_layout::TrackLayout;
        let mut timeline = Timeline::new(32.0);
        let tracks = [Track::new("Keys", TrackKind::Synth)];
        let source = dummy_midi_clip(0, 0.0, false);
        let mut id = source.id;
        timeline.insert_midi_clip(source);
        timeline.insert_audio_clip(dummy_audio_clip(0, 2.0, true));
        timeline.insert_midi_clip(dummy_midi_clip(0, 3.0, false));
        for i in 0..24 {
            let copy = timeline.plan_duplicate(&[], &[id], &tracks).unwrap();
            assert_eq!(copy.midi[0].start_beat, 5.0 + 2.0 * f64::from(i));
            assert_ne!(copy.midi[0].id, id);
            id = copy.midi[0].id;
            timeline.insert_midi_batch(copy.midi);
            assert_eq!(timeline.arrangement_edit_selection(0), (vec![], vec![id]));
        }
        let mut layout = TrackLayout::uniform(1, 64.0);
        layout.assign_layers(
            timeline
                .midi_clips()
                .map(|c| (0, c.start_beat, c.end_beat(), c.id))
                .chain(
                    timeline
                        .audio_clips()
                        .map(|c| (0, c.start_beat, c.end_beat(120.0), c.id)),
                )
                .collect(),
        );
        assert!(!layout.has_z_layers(0));
        assert_eq!(timeline.active_audio().unwrap().start_beat, 2.0);
    }

    #[test]
    fn duplicating_linked_clips_or_their_track_preserves_the_crossfade_gains() {
        use crate::audio::crossfade;
        use elevate::musical::sample_edit::{ClipFade, Crossfade};

        let mut timeline = Timeline::new(32.);
        let tracks = [Track::new("Vox", TrackKind::Audio)];
        let mut outgoing = dummy_audio_clip(0, 0., false);
        let mut incoming = dummy_audio_clip(0, 0.5, false);
        let ids = [outgoing.id, incoming.id];
        // The original head of a split family may no longer exist.
        let root = ClipId::fresh();
        outgoing.processing.edit.crossfade_root = Some(root);
        incoming.processing.edit.crossfade = Some(Crossfade {
            from: root,
            center: 37,
        });
        incoming.processing.edit.fades[1] = ClipFade {
            start_us: 400_000,
            end_us: 500_000,
            bend: -7,
        };
        let fades = incoming.processing.edit.fades;
        timeline.insert_audio_clip(outgoing);
        timeline.insert_audio_clip(incoming);
        let single = timeline.plan_duplicate(&ids[1..], &[], &tracks).unwrap();
        assert!(single.audio[0].processing.edit.crossfade.is_none());
        let copy = timeline.plan_duplicate(&ids, &[], &tracks).unwrap();
        timeline.remap_tracks(&[Some(0), Some(0)], &[Some(0)]);
        let duplicate_track: Vec<_> = timeline
            .audio_clips()
            .filter(|c| c.track == 1)
            .cloned()
            .collect();
        let original = crossfade::prepare(
            timeline.audio_clips().filter(|c| c.track == 0),
            48_000,
            120.,
        );
        for (clips, offset) in [(&copy.audio, 36_000_u64), (&duplicate_track, 0)] {
            let a = clips
                .iter()
                .find(|c| c.processing.edit.crossfade.is_none())
                .unwrap();
            let b = clips
                .iter()
                .find(|c| c.processing.edit.crossfade.is_some())
                .unwrap();
            assert_eq!(b.processing.edit.fades, fades);
            assert_ne!(a.crossfade_root(), root);
            assert_eq!(
                b.processing.edit.crossfade.unwrap().from,
                a.crossfade_root()
            );
            let ramps = crossfade::prepare(clips.iter(), 48_000, 120.);
            for (source, cloned) in ids.into_iter().zip([a.id, b.id]) {
                assert!(!ids.contains(&cloned));
                assert_eq!(original[&source].len(), ramps[&cloned].len());
                for (before, after) in original[&source].iter().zip(&ramps[&cloned]) {
                    for frame in 12_000..36_000 {
                        assert_eq!(
                            before.gain(frame).to_bits(),
                            after.gain(frame + offset).to_bits()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn duplicate_short_audio_stays_sample_tight_at_fractional_tempo() {
        let mut timeline = Timeline::new(32.0);
        timeline.tempo = elevate::musical::time::Tempo::new(137.5).unwrap();
        let tracks = [Track::new("Chop", TrackKind::Audio)];
        let mut source = dummy_audio_clip(0, 0.125, false);
        source.trim_start = 0.05;
        source.trim_len = Some(1021.0 / 48_000.0);
        let wave = source.file.clone();
        timeline.insert_audio_clip(source);
        for _ in 0..64 {
            let active = timeline.active_audio().unwrap();
            let right = active.end_beat(timeline.tempo.bpm());
            let mut plan = timeline.plan_duplicate(&[active.id], &[], &tracks).unwrap();
            let copy = plan.audio.pop().unwrap();
            assert_eq!(copy.start_beat, right);
            assert!(Arc::ptr_eq(&copy.file, &wave));
            assert_eq!(copy.trim_start, 0.05);
            timeline.insert_audio_clip(copy);
        }
    }

    #[test]
    fn duplicate_mixed_group_finds_first_shared_gap_preserving_offsets() {
        let mut timeline = Timeline::new(32.0);
        let tracks = [
            Track::new("Loop", TrackKind::Audio),
            Track::new("Keys", TrackKind::Synth),
        ];
        let audio = dummy_audio_clip(0, 1.0, false);
        let midi = dummy_midi_clip(1, 2.0, false);
        let ids = (audio.id, midi.id);
        timeline.insert_audio_clip(audio);
        timeline.insert_midi_clip(midi);
        // The first obstacle moves the group's start from 4 to 5. That makes
        // its MIDI part intersect [7, 8), so the next valid group starts at 7.
        for (track, beat) in [(0, 4.0), (1, 7.0), (0, 8.0), (1, 10.0), (2, 7.0)] {
            timeline.insert_audio_clip(dummy_audio_clip(track, beat, false));
        }
        let copy = timeline
            .plan_duplicate(&[ids.0], &[ids.1], &tracks)
            .unwrap();
        assert_eq!(copy.audio[0].start_beat, 7.0);
        assert_eq!(copy.midi[0].start_beat, 8.0);
        assert_eq!(
            timeline
                .audio_clips()
                .find(|c| c.id == ids.0)
                .unwrap()
                .start_beat,
            1.0
        );
        assert_eq!(timeline.midi_clip.as_ref().unwrap().start_beat, 2.0);
    }

    #[test]
    fn duplicate_automation_follows_the_actual_destination_only_when_enabled() {
        use elevate::musical::track_automation::AutomationParam;
        let mut timeline = Timeline::new(32.0);
        let tracks = [Track::new("Keys", TrackKind::Synth)];
        let source = dummy_midi_clip(0, 0.0, false);
        let id = source.id;
        timeline.insert_midi_clip(source);
        timeline.insert_audio_clip(dummy_audio_clip(0, 2.0, false));
        let track = tracks[0].id;
        let lane = timeline.automation.lane_mut(track, AutomationParam::Volume);
        lane.upsert(0.25, 0.2);
        lane.upsert(2.25, 0.8);
        for enabled in [false, true] {
            timeline.automation_follow_clips = enabled;
            let copies = timeline.plan_duplicate(&[], &[id], &tracks).unwrap();
            copies.paste_automation(&mut timeline);
            let points = timeline
                .automation
                .lane_mut(track, AutomationParam::Volume)
                .points();
            assert_eq!(points.len(), if enabled { 3 } else { 2 });
            assert_eq!((points[1].beat, points[1].value), (2.25, 0.8));
            if enabled {
                assert_eq!((points[2].beat, points[2].value), (3.25, 0.2));
            }
        }
    }

    #[test]
    fn duplicate_preserves_intentional_layers_and_holes_inside_the_selection() {
        let mut timeline = Timeline::new(32.0);
        let tracks = [Track::new("Loop", TrackKind::Audio)];
        let mut ids = Vec::new();
        for beat in [0.0, 0.5, 3.0] {
            let clip = dummy_audio_clip(0, beat, false);
            ids.push(clip.id);
            timeline.insert_audio_clip(clip);
        }
        timeline.insert_audio_clip(dummy_audio_clip(0, 5.5, true));
        let copy = timeline.plan_duplicate(&ids, &[], &tracks).unwrap();
        let mut starts: Vec<_> = copy.audio.iter().map(|c| c.start_beat).collect();
        starts.sort_by(f64::total_cmp);
        assert_eq!(starts, [4.0, 4.5, 7.0]);
    }

    #[test]
    fn collect_extraction_sources_filters_grouped_and_deduplicates() {
        let group = Track::new("Group", TrackKind::Group);
        let mut child = Track::new("Child", TrackKind::Audio);
        child.parent = Some(group.id);
        let root = Track::new("Standalone", TrackKind::Synth);
        let tracks = vec![group, child.clone(), root.clone()];

        assert_eq!(
            collect_extraction_sources(
                &tracks,
                [1, 1, 2, 99].into_iter(),
                ExtractScope::GroupedOnly,
            ),
            vec![child.id]
        );
        assert_eq!(
            collect_extraction_sources(&tracks, [1, 1, 2, 99].into_iter(), ExtractScope::AnySource,),
            vec![child.id, root.id]
        );
    }
}
