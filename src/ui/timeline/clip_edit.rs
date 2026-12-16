//! Arrangement edits that leave audio and MIDI sources intact.
use super::{DragKind, Timeline};
use crate::audio::AudioClip;
use elevate::musical::{
    clip::{ClipId, MidiClip},
    track::Track,
};
use std::collections::HashMap;

struct ClipTrackMoves {
    audio: Vec<(ClipId, usize)>,
    midi: Vec<(ClipId, usize)>,
}

const MIN_SPLIT_BEATS: f64 = 1.0 / 32.0;

fn can_split_bounds(start: f64, end: f64, beat: f64) -> bool {
    beat.is_finite() && beat - start >= MIN_SPLIT_BEATS && end - beat >= MIN_SPLIT_BEATS
}

fn split_midi_clip_at(left: &mut MidiClip, beat: f64) -> Option<MidiClip> {
    if left.props.locked || !can_split_bounds(left.start_beat, left.end_beat(), beat) {
        return None;
    }
    let mut right = left.duplicate();
    let length = beat - left.start_beat;
    right.trim_start += length;
    right.trim_len = Some(left.end_beat() - beat);
    right.start_beat = beat;
    left.trim_len = Some(length);
    Some(right)
}

fn split_audio_clip_at(
    left: &mut AudioClip,
    beat: f64,
    bpm: f64,
    has_crossfade_partner: bool,
) -> Option<AudioClip> {
    if left.props.locked || !can_split_bounds(left.start_beat, left.end_beat(bpm), beat) {
        return None;
    }
    let beats_per_second = bpm / 60.0;
    let mut right = left.duplicate();
    let root = left.crossfade_root();
    if left.processing.edit.crossfade_root.is_some()
        || left.processing.edit.crossfade.is_some()
        || has_crossfade_partner
    {
        left.processing.edit.crossfade_root = Some(root);
        right.processing.edit.crossfade_root = Some(root);
        right.processing.edit.crossfade = left.processing.edit.crossfade;
    }
    let length = (beat - left.start_beat) / beats_per_second;
    right.trim_start += length;
    right.trim_len = Some(left.length_seconds() - length);
    right.start_beat = beat;
    left.trim_len = Some(length);
    Some(right)
}

fn is_clip_trimmed(trim_start: f64, trim_len: Option<f64>) -> bool {
    trim_start > 0.0 || trim_len.is_some()
}

fn replace_split_ids(selected: &mut [ClipId], replacements: &HashMap<ClipId, ClipId>) {
    for id in selected.iter_mut() {
        if let Some(&right_id) = replacements.get(id) {
            *id = right_id;
        }
    }
}

impl Timeline {
    /// (start, end, initial trim in beats, is trimmed).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clip_extent(&self, kind: DragKind) -> Option<(f64, f64, f64, bool)> {
        let beats_per_second = self.tempo.beats_per_second();
        match kind {
            DragKind::Midi => self.midi_clip.as_ref().map(|c| {
                (
                    c.start_beat,
                    c.end_beat(),
                    c.trim_start,
                    is_clip_trimmed(c.trim_start, c.trim_len),
                )
            }),
            DragKind::Audio => self.clip.as_ref().map(|c| {
                (
                    c.start_beat,
                    c.end_beat(self.tempo.bpm()),
                    c.trim_start * beats_per_second,
                    is_clip_trimmed(c.trim_start, c.trim_len),
                )
            }),
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn can_split_clip(&self, kind: DragKind, beat: f64) -> bool {
        self.clip_extent(kind)
            .is_some_and(|(start, end, _, _)| can_split_bounds(start, end, beat))
    }

    pub(crate) fn can_split_clips(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        beat: f64,
    ) -> bool {
        if !beat.is_finite() {
            return false;
        }
        let bpm = self.tempo.bpm();
        self.audio_clips().any(|clip| {
            audio_ids.contains(&clip.id)
                && !clip.props.locked
                && can_split_bounds(clip.start_beat, clip.end_beat(bpm), beat)
        }) || self.midi_clips().any(|clip| {
            midi_ids.contains(&clip.id)
                && !clip.props.locked
                && can_split_bounds(clip.start_beat, clip.end_beat(), beat)
        })
    }

    /// Both halves keep their source offsets; nothing is decoded and no notes are cut.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn split_clip(&mut self, kind: DragKind, beat: f64) -> bool {
        let (audio_ids, midi_ids) = match kind {
            DragKind::Audio => (
                self.clip.as_ref().map(|c| vec![c.id]).unwrap_or_default(),
                Vec::new(),
            ),
            DragKind::Midi => (
                Vec::new(),
                self.midi_clip
                    .as_ref()
                    .map(|c| vec![c.id])
                    .unwrap_or_default(),
            ),
        };
        self.split_clips(&audio_ids, &midi_ids, beat).is_some()
    }

    /// Splits every unlocked clip in `(audio_ids, midi_ids)` that spans `beat`.
    /// Returns `(new_audio_right_ids, new_midi_right_ids)` when at least one clip was split.
    pub(crate) fn split_clips(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        beat: f64,
    ) -> Option<(Vec<ClipId>, Vec<ClipId>)> {
        if !self.can_split_clips(audio_ids, midi_ids, beat) {
            return None;
        }
        let new_midi = self.split_midi_clips_at(midi_ids, beat);
        let new_audio = self.split_audio_clips_at(audio_ids, beat);
        if new_midi.is_empty() && new_audio.is_empty() {
            None
        } else {
            Some((new_audio, new_midi))
        }
    }

    fn split_midi_clips_at(&mut self, midi_ids: &[ClipId], beat: f64) -> Vec<ClipId> {
        let splittable: Vec<ClipId> = self
            .midi_clips()
            .filter(|clip| {
                midi_ids.contains(&clip.id)
                    && !clip.props.locked
                    && can_split_bounds(clip.start_beat, clip.end_beat(), beat)
            })
            .map(|clip| clip.id)
            .collect();
        if splittable.is_empty() {
            return Vec::new();
        }
        let prev_active = self.midi_clip.as_ref().map(|c| c.id);
        let mut prev_selected = self.selected_midi.clone();
        let prev_focused_audio = self.focused_audio;
        let before = self.midi_edit_draft(&splittable);
        let mut right_halves = Vec::with_capacity(splittable.len());
        let mut replacements = HashMap::with_capacity(splittable.len());
        for clip in self.midi_clips_mut() {
            if splittable.contains(&clip.id)
                && let Some(right) = split_midi_clip_at(clip, beat)
            {
                replacements.insert(clip.id, right.id);
                right_halves.push(right);
            }
        }
        let new_ids: Vec<ClipId> = right_halves.iter().map(|c| c.id).collect();
        let target_active = prev_active
            .and_then(|id| replacements.get(&id).copied())
            .or_else(|| new_ids.last().copied());
        for right in right_halves {
            self.insert_midi_clip(right);
        }
        if let Some(active_id) = target_active {
            self.focus_midi_clip(active_id);
        }
        self.focused_audio = prev_focused_audio;
        if prev_selected.is_empty() {
            self.selected_midi = new_ids.clone();
        } else {
            replace_split_ids(&mut prev_selected, &replacements);
            self.selected_midi = prev_selected;
        }
        let mut touched = splittable;
        touched.extend(new_ids.iter().copied());
        self.commit_midi_edit(before, &touched);
        new_ids
    }

    fn split_audio_clips_at(&mut self, audio_ids: &[ClipId], beat: f64) -> Vec<ClipId> {
        let bpm = self.tempo.bpm();
        let splittable: Vec<(ClipId, bool)> = self
            .audio_clips()
            .filter(|clip| {
                audio_ids.contains(&clip.id)
                    && !clip.props.locked
                    && can_split_bounds(clip.start_beat, clip.end_beat(bpm), beat)
            })
            .map(|clip| {
                let root = clip.crossfade_root();
                let partner = self
                    .other_audio_clips
                    .iter()
                    .chain(self.clip.iter())
                    .any(|other| {
                        other.id != clip.id
                            && other
                                .processing
                                .edit
                                .crossfade
                                .is_some_and(|f| f.from == root)
                    });
                (clip.id, partner)
            })
            .collect();
        if splittable.is_empty() {
            return Vec::new();
        }
        let prev_active = self.clip.as_ref().map(|c| c.id);
        let was_focused = self.focused_audio.is_some() && self.focused_audio == prev_active;
        let mut right_halves = Vec::with_capacity(splittable.len());
        let mut replacements = HashMap::with_capacity(splittable.len());
        for clip in self.audio_clips_mut() {
            if let Some(&(_, partner)) = splittable.iter().find(|&&(id, _)| id == clip.id)
                && let Some(right) = split_audio_clip_at(clip, beat, bpm, partner)
            {
                replacements.insert(clip.id, right.id);
                right_halves.push(right);
            }
        }
        let new_ids: Vec<ClipId> = right_halves.iter().map(|c| c.id).collect();
        let target_active = prev_active
            .and_then(|id| replacements.get(&id).copied())
            .or_else(|| new_ids.last().copied());
        for right in right_halves {
            self.insert_audio_clip(right);
        }
        if let Some(active_id) = target_active {
            self.activate_audio_clip_by_id(active_id, was_focused || self.selected_midi.is_empty());
        }
        if self.selected_audio.is_empty() {
            self.selected_audio = new_ids.clone();
        } else {
            replace_split_ids(&mut self.selected_audio, &replacements);
        }
        self.mark_history_dirty();
        new_ids
    }

    pub(crate) fn has_trimmed_clips(&self, audio_ids: &[ClipId], midi_ids: &[ClipId]) -> bool {
        self.audio_clips().any(|clip| {
            audio_ids.contains(&clip.id)
                && !clip.props.locked
                && is_clip_trimmed(clip.trim_start, clip.trim_len)
        }) || self.midi_clips().any(|clip| {
            midi_ids.contains(&clip.id)
                && !clip.props.locked
                && is_clip_trimmed(clip.trim_start, clip.trim_len)
        })
    }

    /// Recovers hidden content while preserving its timeline alignment.
    /// If the origin would fall before zero, keeps that initial trim.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn restore_clip_trim(&mut self, kind: DragKind) {
        let (audio_ids, midi_ids) = match kind {
            DragKind::Audio => (
                self.clip.as_ref().map(|c| vec![c.id]).unwrap_or_default(),
                Vec::new(),
            ),
            DragKind::Midi => (
                Vec::new(),
                self.midi_clip
                    .as_ref()
                    .map(|c| vec![c.id])
                    .unwrap_or_default(),
            ),
        };
        self.restore_clips_trim(&audio_ids, &midi_ids);
    }

    pub(crate) fn restore_clips_trim(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
    ) -> usize {
        let beats_per_second = self.tempo.beats_per_second();
        let mut restored = 0usize;
        let midi_targets: Vec<ClipId> = self
            .midi_clips()
            .filter(|c| {
                midi_ids.contains(&c.id)
                    && !c.props.locked
                    && is_clip_trimmed(c.trim_start, c.trim_len)
            })
            .map(|c| c.id)
            .collect();
        if !midi_targets.is_empty() {
            restored += midi_targets.len();
            self.change_midi_clips_by_ids(&midi_targets, |c| {
                let recovered = c.trim_start.min(c.start_beat);
                c.start_beat -= recovered;
                c.trim_start -= recovered;
                c.trim_len = None;
            });
        }
        let audio_targets: Vec<ClipId> = self
            .audio_clips()
            .filter(|c| {
                audio_ids.contains(&c.id)
                    && !c.props.locked
                    && is_clip_trimmed(c.trim_start, c.trim_len)
            })
            .map(|c| c.id)
            .collect();
        if !audio_targets.is_empty() {
            restored += audio_targets.len();
            self.change_audio_clips_by_ids(&audio_targets, |c| {
                let recovered = c.trim_start.min(c.start_beat / beats_per_second);
                c.start_beat -= recovered * beats_per_second;
                c.trim_start -= recovered;
                c.trim_len = None;
            });
        }
        restored
    }

    fn plan_clip_track_shifts(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        tracks: &[Track],
        delta: isize,
    ) -> Result<ClipTrackMoves, &'static str> {
        const ERR: &str = "The clips are locked or the selection does not fit on those tracks";
        if delta == 0 {
            return Ok(ClipTrackMoves {
                audio: Vec::new(),
                midi: Vec::new(),
            });
        }
        let mut audio = Vec::new();
        for clip in self.audio_clips().filter(|c| audio_ids.contains(&c.id)) {
            if clip.props.locked {
                return Err(ERR);
            }
            let next = Self::shift_clip_track(tracks, clip.track, delta).ok_or(ERR)?;
            audio.push((clip.id, next));
        }
        let mut midi = Vec::new();
        for clip in self.midi_clips().filter(|c| midi_ids.contains(&c.id)) {
            if clip.props.locked {
                return Err(ERR);
            }
            let next = Self::shift_clip_track(tracks, clip.track, delta).ok_or(ERR)?;
            midi.push((clip.id, next));
        }
        Ok(ClipTrackMoves { audio, midi })
    }

    pub(crate) fn can_shift_clips_track(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        tracks: &[Track],
        delta: isize,
    ) -> bool {
        self.plan_clip_track_shifts(audio_ids, midi_ids, tracks, delta)
            .is_ok_and(|moves| !moves.audio.is_empty() || !moves.midi.is_empty())
    }

    pub(crate) fn shift_clips_track(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        tracks: &[Track],
        delta: isize,
    ) -> Result<usize, &'static str> {
        let moves = self.plan_clip_track_shifts(audio_ids, midi_ids, tracks, delta)?;
        let count = moves.audio.len() + moves.midi.len();
        if count == 0 {
            return Ok(0);
        }
        if !moves.midi.is_empty() {
            let ids: Vec<ClipId> = moves.midi.iter().map(|(id, _)| *id).collect();
            self.change_midi_clips_by_ids(&ids, |clip| {
                if let Some(&(_, next)) = moves.midi.iter().find(|&&(id, _)| id == clip.id) {
                    clip.track = next;
                }
            });
        }
        if !moves.audio.is_empty() {
            let ids: Vec<ClipId> = moves.audio.iter().map(|(id, _)| *id).collect();
            self.change_audio_clips_by_ids(&ids, |clip| {
                if let Some(&(_, next)) = moves.audio.iter().find(|&&(id, _)| id == clip.id) {
                    clip.track = next;
                }
            });
        }
        Ok(count)
    }
}
