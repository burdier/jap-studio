//! Clipboard, duplicate, multi-delete, and split-to-new-track for Audio and MIDI clips.
#![deny(clippy::type_complexity)]
#![deny(clippy::fn_params_excessive_bools)]
#![warn(clippy::too_many_lines)]
use super::{
    DawApp,
    timeline::{
        DragKind,
        automation_follow::{
            ClipAutomationMove, TrackAutomationSlice, copy_track_automation_range,
            delete_track_automation_range, paste_track_automation_range,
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

impl DawApp {
    fn selected_audio_ids(&self) -> Vec<ClipId> {
        if !self.timeline.selected_audio.is_empty() {
            return self.timeline.selected_audio.clone();
        }
        self.timeline
            .active_audio()
            .filter(|c| Some(c.id) == self.timeline.focused_audio && self.cursor_row == c.track)
            .map(|c| vec![c.id])
            .unwrap_or_default()
    }

    /// Single source of truth for selected IDs in Arrangement (Audio, MIDI).
    fn arrangement_selection(&self) -> (Vec<ClipId>, Vec<ClipId>) {
        (
            self.selected_audio_ids(),
            self.timeline.selected_midi.clone(),
        )
    }

    /// Same as [`arrangement_selection`], falling back to the clip under the cursor if none is selected.
    fn arrangement_selection_or_cursor(&mut self) -> (Vec<ClipId>, Vec<ClipId>) {
        let (mut audio_ids, mut midi_ids) = self.arrangement_selection();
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
        let (audio_ids, midi_ids) = self.arrangement_selection_or_cursor();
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
        if cut {
            let any_locked = selection_has_locked(
                midi_board.iter().map(|(_, c)| c.props.locked),
                audio_board.iter().map(|(_, c)| c.props.locked),
            );
            if any_locked {
                self.status_message = self.tr("clip.locked_selection").into();
                return;
            }
            let bpm = self.timeline.tempo.bpm();
            let cut_ranges: Vec<_> = if self.timeline.automation_follow_clips {
                midi_board
                    .iter()
                    .map(|(tid, c)| (*tid, c.start_beat, c.end_beat()))
                    .chain(
                        audio_board
                            .iter()
                            .map(|(tid, c)| (*tid, c.start_beat, c.end_beat(bpm))),
                    )
                    .collect()
            } else {
                Vec::new()
            };
            if !midi_ids.is_empty() && !self.remove_arrangement_midi(&midi_ids) {
                return;
            }
            if !audio_ids.is_empty() {
                self.remove_arrangement_audio(&audio_ids);
                self.timeline.mark_history_dirty();
            }
            for (tid, s, e) in cut_ranges {
                delete_track_automation_range(&mut self.timeline.automation, tid, s, e);
            }
            if self.timeline.automation_follow_clips {
                self.publish_all_automation();
            }
            self.commit_history_now("Cut clips");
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
        let audio_copies = self
            .timeline
            .audio_clipboard
            .iter()
            .map(|(track, clip)| {
                let (dest, fb) = plan_paste_target(&self.tracks, *track, fallback_track)?;
                used_fallback |= fb;
                let mut copy = clip.duplicate();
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

    /// Duplicates the entire active selection (MIDI, Audio, or mixed) immediately after it.
    pub(in crate::ui) fn duplicate_arrangement_selection(&mut self) {
        let (audio_ids, midi_ids) = self.arrangement_selection_or_cursor();
        self.duplicate_clip_ids(&audio_ids, &midi_ids);
    }

    /// Duplicates `audio_ids` and `midi_ids` immediately after their combined span.
    pub(in crate::ui) fn duplicate_clip_ids(&mut self, audio_ids: &[ClipId], midi_ids: &[ClipId]) {
        if audio_ids.is_empty() && midi_ids.is_empty() {
            return;
        }
        let total_selected = audio_ids.len() + midi_ids.len();
        if self.selection_is_locked(audio_ids, midi_ids) {
            self.status_message = self
                .tr(if total_selected > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return;
        }
        let Some(span) = self.selection_span_beats(audio_ids, midi_ids) else {
            return;
        };
        let auto_moves: Vec<ClipAutomationMove> = if self.timeline.automation_follow_clips {
            let bpm = self.timeline.tempo.bpm();
            self.timeline
                .audio_clips()
                .filter(|c| audio_ids.contains(&c.id))
                .filter_map(|c| {
                    let tid = self.tracks.get(c.track)?.id;
                    Some(ClipAutomationMove {
                        src_track: tid,
                        src_start: c.start_beat,
                        src_end: c.end_beat(bpm),
                        dest_track: tid,
                        dest_start: c.start_beat + span,
                    })
                })
                .chain(
                    self.timeline
                        .midi_clips()
                        .filter(|c| midi_ids.contains(&c.id))
                        .filter_map(|c| {
                            let tid = self.tracks.get(c.track)?.id;
                            Some(ClipAutomationMove {
                                src_track: tid,
                                src_start: c.start_beat,
                                src_end: c.end_beat(),
                                dest_track: tid,
                                dest_start: c.start_beat + span,
                            })
                        }),
                )
                .collect()
        } else {
            Vec::new()
        };
        if audio_ids.is_empty() {
            self.duplicate_arrangement_midi(midi_ids);
            self.duplicate_clip_automation(&auto_moves);
            return;
        }
        let audio_copies: Vec<_> = self
            .timeline
            .audio_clips()
            .filter(|c| audio_ids.contains(&c.id))
            .map(|c| {
                let mut copy = c.duplicate();
                copy.start_beat = c.start_beat + span;
                copy
            })
            .collect();
        let midi_copies: Vec<_> = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| {
                let mut copy = c.duplicate();
                copy.start_beat = c.start_beat + span;
                copy
            })
            .collect();
        let total = self.insert_clip_copies(audio_copies, midi_copies, "Duplicate clips");
        if total > 0 {
            self.duplicate_clip_automation(&auto_moves);
            self.status_message = format!(
                "{total} {} duplicated",
                if total == 1 { "clip" } else { "clips" }
            );
        }
    }

    fn duplicate_clip_automation(&mut self, moves: &[ClipAutomationMove]) {
        if moves.is_empty() || !self.timeline.automation_follow_clips {
            return;
        }
        let mut changed = false;
        for m in moves {
            let lanes = copy_track_automation_range(
                &self.timeline.automation,
                m.src_track,
                m.src_start,
                m.src_end,
            );
            if !lanes.is_empty() {
                paste_track_automation_range(
                    &mut self.timeline.automation,
                    m.dest_track,
                    m.dest_start,
                    (m.src_end - m.src_start).max(0.0),
                    &lanes,
                );
                changed = true;
            }
        }
        if changed {
            self.publish_all_automation();
            self.commit_history_now("Duplicate clips");
        }
    }

    fn selection_span_beats(&self, audio_ids: &[ClipId], midi_ids: &[ClipId]) -> Option<f64> {
        let bpm = self.timeline.tempo.bpm();
        let first = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| c.start_beat)
            .chain(
                self.timeline
                    .audio_clips()
                    .filter(|c| audio_ids.contains(&c.id))
                    .map(|c| c.start_beat),
            )
            .reduce(f64::min)?;
        let last = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| c.end_beat())
            .chain(
                self.timeline
                    .audio_clips()
                    .filter(|c| audio_ids.contains(&c.id))
                    .map(|c| c.end_beat(bpm)),
            )
            .reduce(f64::max)?;
        Some((last - first).max(0.25))
    }

    /// Deletes all selected clips (MIDI, Audio, or mixed), respecting locks.
    pub(in crate::ui) fn delete_arrangement_selection(&mut self) -> bool {
        let (audio_ids, midi_ids) = self.arrangement_selection();
        self.delete_clip_ids(&audio_ids, &midi_ids)
    }

    /// Deletes all specified clips (MIDI, Audio, or mixed), respecting locks.
    pub(in crate::ui) fn delete_clip_ids(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) -> bool {
        if audio_ids.is_empty() && midi_ids.is_empty() {
            return false;
        }
        let total_selected = audio_ids.len() + midi_ids.len();
        if self.selection_is_locked(audio_ids, midi_ids) {
            self.status_message = self
                .tr(if total_selected > 1 {
                    "clip.locked_selection"
                } else {
                    "clip.locked"
                })
                .into();
            return true;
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
        let mut removed = 0usize;
        if !midi_ids.is_empty()
            && let Ok(n) = self.timeline.delete_selected_midi(midi_ids)
        {
            removed += n;
            self.reconcile_arrangement_midi_focus();
        }
        if !audio_ids.is_empty() {
            removed += self.remove_arrangement_audio(audio_ids);
        }
        if removed > 0 {
            for (tid, s, e) in delete_ranges {
                delete_track_automation_range(&mut self.timeline.automation, tid, s, e);
            }
            if self.timeline.automation_follow_clips {
                self.publish_all_automation();
            }
            self.timeline.mark_history_dirty();
            self.publish_clip_edit();
            self.commit_history_now("Delete clips");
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

    pub(in crate::ui) fn remove_arrangement_audio(&mut self, ids: &[ClipId]) -> usize {
        let removed = self.timeline.remove_unlocked_audio_clips(ids);
        self.timeline.retain_existing_selected_audio();
        if self
            .timeline
            .focused_audio
            .is_some_and(|id| ids.contains(&id))
        {
            self.timeline.focused_audio = None;
        }
        self.timeline.overlap.clear_selection();
        removed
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
    fn duplicate_span_combines_audio_and_midi_preserving_locked_filter() {
        let audio = dummy_audio_clip(0, 1.0, false);
        let midi = dummy_midi_clip(1, 2.0, false);
        let span = (midi.end_beat().max(audio.end_beat(120.0)) - audio.start_beat).max(0.25);
        assert!((span - 3.0).abs() < 1e-9);
        assert!((audio.start_beat + span - 4.0).abs() < 1e-9);
        assert!((midi.start_beat + span - 5.0).abs() < 1e-9);
        assert_eq!(audio.duplicate().start_beat, 1.0);
        assert_eq!(midi.duplicate().start_beat, 2.0);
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
