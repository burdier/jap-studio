//! Arrangement edits that leave audio and MIDI sources intact.
use super::{DragKind, Timeline};
use crate::audio::AudioClip;
use elevate::musical::{
    clip::{ClipId, MidiClip},
    track::Track,
};

struct ClipTrackMoves {
    audio: Vec<(ClipId, usize)>,
    midi: Vec<(ClipId, usize)>,
}

const MIN_SPLIT_BEATS: f64 = 1.0 / 32.0;

fn can_split_bounds(start: f64, end: f64, beat: f64) -> bool {
    beat.is_finite() && beat - start >= MIN_SPLIT_BEATS && end - beat >= MIN_SPLIT_BEATS
}

/// Trimming also changes the loop period. A suffix can use a single trim
/// only at a cycle boundary or when it ends before the next wrap.
fn split_offset(looped: bool, cycle: f64, elapsed: f64, remaining: f64) -> Option<f64> {
    if !looped {
        return Some(elapsed);
    }
    if !cycle.is_finite() || cycle <= 0. {
        return None;
    }
    let phase = elapsed.rem_euclid(cycle);
    const EPS: f64 = 1e-9;
    if phase < EPS || cycle - phase < EPS {
        return Some(0.);
    }
    (phase + remaining <= cycle + EPS).then_some(phase)
}

fn split_midi_clip_at(left: &mut MidiClip, beat: f64) -> Option<MidiClip> {
    if left.props.locked || !can_split_bounds(left.start_beat, left.end_beat(), beat) {
        return None;
    }
    let mut right = left.duplicate();
    let length = beat - left.start_beat;
    let remaining = left.end_beat() - beat;
    if let Some(offset) = split_offset(left.props.looped, left.cycle_beats(), length, remaining) {
        right.trim_start += offset;
    } else {
        // The right half needs an initial partial cycle and a different wrap
        // point. Use the rendered MIDI window once, retaining the source on
        // the left. Don't apply its performance transforms a second time.
        right.pattern = left.playback_pattern();
        right.trim_start = length;
        right.props.looped = false;
        right.props.takes = None;
        right.muted_notes.clear();
        right.detach_drum_link();
        right.arp = None;
        right.motion = Default::default();
        right.chord_accent = Default::default();
        right.operators = Default::default();
        right.groove = None;
    }
    right.trim_len = Some(remaining);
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
    let length = (beat - left.start_beat) / beats_per_second;
    let remaining = left.length_seconds() - length;
    let offset = split_offset(left.props.looped, left.cycle_seconds(), length, remaining)?;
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
    right.trim_start += offset;
    right.trim_len = Some(remaining);
    right.start_beat = beat;
    left.trim_len = Some(length);
    Some(right)
}

fn is_clip_trimmed(trim_start: f64, trim_len: Option<f64>) -> bool {
    trim_start > 0.0 || trim_len.is_some()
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

    /// An unsuccessful keyboard split must never jump to a neighbouring clip.
    pub(in crate::ui) fn split_targets_at_cursor(
        &self,
        track: usize,
        beat: f64,
    ) -> (Vec<ClipId>, Vec<ClipId>) {
        if self.focused_audio.is_some()
            || !self.selected_audio.is_empty()
            || !self.selected_midi.is_empty()
        {
            return self.arrangement_edit_selection(track);
        }
        let bpm = self.tempo.bpm();
        let audio = self
            .audio_clips()
            .filter(|c| c.track == track && beat > c.start_beat && beat < c.end_beat(bpm))
            .map(|c| c.id)
            .collect();
        let midi = self
            .midi_clips()
            .filter(|c| c.track == track && beat > c.start_beat && beat < c.end_beat())
            .map(|c| c.id)
            .collect();
        (audio, midi)
    }

    /// Preflight the entire group before changing any audio or MIDI source.
    pub(in crate::ui) fn split_needs_audio_consolidation(&self, ids: &[ClipId], beat: f64) -> bool {
        let bpm = self.tempo.bpm();
        self.audio_clips().any(|clip| {
            if !clip.props.looped
                || clip.props.locked
                || !ids.contains(&clip.id)
                || !can_split_bounds(clip.start_beat, clip.end_beat(bpm), beat)
            {
                return false;
            }
            let elapsed = (beat - clip.start_beat) / (bpm / 60.);
            split_offset(
                true,
                clip.cycle_seconds(),
                elapsed,
                clip.length_seconds() - elapsed,
            )
            .is_none()
        })
    }

    pub(crate) fn can_split_clips(
        &self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        beat: f64,
    ) -> bool {
        if !beat.is_finite() || self.split_needs_audio_consolidation(audio_ids, beat) {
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
        // A pre-cut region, layer or delayed mouse-up still refers to the old IDs.
        self.time_selection = None;
        self.keyboard_track_target = None;
        self.hover_clip = None;
        self.pending_narrow_selection = None;
        self.pending_clip_bar = None;
        self.overlap.clear_selection();
        self.mark_history_dirty();
        Some((new_audio, new_midi))
    }

    fn split_midi_clips_at(&mut self, midi_ids: &[ClipId], beat: f64) -> Vec<ClipId> {
        let selected = std::mem::take(&mut self.selected_midi);
        if midi_ids.is_empty() {
            return Vec::new();
        }
        let active = self.midi_clip.as_ref().map(|c| c.id);
        let mut locked = Vec::new();
        let mut right_halves = Vec::new();
        let mut focus = None;
        for clip in self
            .midi_clips_mut()
            .filter(|clip| midi_ids.contains(&clip.id))
        {
            if clip.props.locked && selected.contains(&clip.id) {
                locked.push(clip.id);
            } else if let Some(right) = split_midi_clip_at(clip, beat) {
                if Some(clip.id) == active {
                    focus = Some(right.id);
                }
                right_halves.push(right);
            }
        }
        let new_ids: Vec<_> = right_halves.iter().map(|clip| clip.id).collect();
        // duplicate() allocated fresh IDs. Promote exactly one right half after
        // appending the group so transient insertions never replace the selection.
        self.other_midi_clips.extend(right_halves);
        if let Some(id) = focus.or_else(|| new_ids.last().copied()) {
            self.focus_midi_clip(id);
            self.selected_midi.clone_from(&new_ids);
            self.selected_midi.extend(locked);
        }
        new_ids
    }

    fn split_audio_clips_at(&mut self, audio_ids: &[ClipId], beat: f64) -> Vec<ClipId> {
        let active = self.clip.as_ref().map(|c| c.id);
        let was_focused = self.focused_audio.take() == active;
        let selected = std::mem::take(&mut self.selected_audio);
        if audio_ids.is_empty() {
            return Vec::new();
        }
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
        let mut locked = Vec::new();
        let mut right_halves = Vec::with_capacity(splittable.len());
        let mut focus = None;
        for clip in self.audio_clips_mut() {
            if clip.props.locked && selected.contains(&clip.id) && audio_ids.contains(&clip.id) {
                locked.push(clip.id);
            } else if let Some(&(_, partner)) = splittable.iter().find(|&&(id, _)| id == clip.id)
                && let Some(right) = split_audio_clip_at(clip, beat, bpm, partner)
            {
                if Some(clip.id) == active {
                    focus = Some(right.id);
                }
                right_halves.push(right);
            }
        }
        let new_ids: Vec<_> = right_halves.iter().map(|clip| clip.id).collect();
        self.other_audio_clips.extend(right_halves);
        if let Some(id) = focus.or_else(|| new_ids.last().copied()) {
            let focus_audio = self.selected_midi.is_empty() || (was_focused && focus.is_some());
            self.activate_audio_clip_by_id(id, focus_audio);
            self.selected_audio.clone_from(&new_ids);
            self.selected_audio.extend(locked);
        }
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
