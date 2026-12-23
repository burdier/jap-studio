//! Selection by ClipId and reversible edits for MIDI clips.
use super::Timeline;
use elevate::musical::{
    clip::{ClipId, MidiClip},
    track::Track,
};
use gpui::{Bounds, Pixels, Point, point, px, size};
use std::collections::{HashMap, HashSet};

pub(in crate::ui) struct EditDraft {
    pub(super) clips: Vec<MidiClip>,
    selected: Vec<ClipId>,
    active: Option<ClipId>,
}

pub(super) struct SelectionBox {
    origin: Point<Pixels>,
    current: Point<Pixels>,
    original: Vec<ClipId>,
    original_audio: Vec<ClipId>,
    moved: bool,
    additive: bool,
    step: i64,
}

// A box ending exactly at a cut or a lane boundary must not select its neighbour.
// A horizontal/vertical sweep still picks the lane/clip under the pointer.
fn intersects<T: PartialOrd>(start: T, end: T, from: T, to: T) -> bool {
    end > from && (start < to || (from == to && start == from))
}

impl Timeline {
    pub(super) fn select_midi_range(&mut self) {
        let Some(active) = &self.midi_clip else {
            return;
        };
        let anchor = self
            .selected_midi
            .last()
            .and_then(|id| self.midi_clips().find(|clip| clip.id == *id))
            .unwrap_or(active);
        let tracks = anchor.track.min(active.track)..=anchor.track.max(active.track);
        let first = anchor.start_beat.min(active.start_beat);
        let last = anchor.end_beat().max(active.end_beat());
        let mut ids: Vec<_> = self
            .midi_clips()
            .filter(|clip| {
                tracks.contains(&clip.track) && clip.start_beat < last && clip.end_beat() > first
            })
            .map(|clip| clip.id)
            .collect();
        ids.retain(|id| *id != anchor.id);
        ids.push(anchor.id);
        self.selected_midi = ids;
    }

    pub(in crate::ui) fn midi_clips(&self) -> impl Iterator<Item = &MidiClip> + Clone {
        self.other_midi_clips.iter().chain(self.midi_clip.iter())
    }

    pub(in crate::ui) fn midi_clips_mut(&mut self) -> impl Iterator<Item = &mut MidiClip> {
        self.other_midi_clips
            .iter_mut()
            .chain(self.midi_clip.iter_mut())
    }

    pub(in crate::ui) fn midi_edit_targets(&self) -> Vec<ClipId> {
        let Some(active) = &self.midi_clip else {
            return Vec::new();
        };
        if self.selected_midi.contains(&active.id) {
            self.selected_midi.clone()
        } else {
            vec![active.id]
        }
    }

    pub(in crate::ui) fn midi_edit_draft(&self, ids: &[ClipId]) -> EditDraft {
        EditDraft {
            clips: self
                .midi_clips()
                .filter(|clip| ids.contains(&clip.id))
                .cloned()
                .collect(),
            selected: self.selected_midi.clone(),
            active: self.midi_clip.as_ref().map(|clip| clip.id),
        }
    }

    pub(in crate::ui) fn commit_midi_edit(&mut self, before: EditDraft, ids: &[ClipId]) {
        let after = self.midi_edit_draft(ids);
        if before.clips.len() == after.clips.len()
            && before.clips.iter().all(|clip| after.clips.contains(clip))
        {
            return;
        }
        self.history_dirty = true;
    }

    pub(in crate::ui) fn mark_history_dirty(&mut self) {
        self.history_dirty = true;
    }

    pub(in crate::ui) fn take_history_dirty(&mut self) -> bool {
        std::mem::take(&mut self.history_dirty)
    }

    fn apply_midi_edit(&mut self, touched: &[ClipId], target: &EditDraft) {
        let existing: HashSet<_> = self.midi_clips().map(|clip| clip.id).collect();
        let replacements: HashMap<_, _> = target.clips.iter().map(|clip| (clip.id, clip)).collect();
        let remove =
            |clip: &MidiClip| touched.contains(&clip.id) && !replacements.contains_key(&clip.id);
        self.other_midi_clips.retain(|clip| !remove(clip));
        if self.midi_clip.as_ref().is_some_and(remove) {
            self.midi_clip = None;
        }
        for clip in self.midi_clips_mut() {
            if let Some(replacement) = replacements.get(&clip.id) {
                *clip = (*replacement).clone();
            }
        }
        self.other_midi_clips.extend(
            target
                .clips
                .iter()
                .filter(|clip| !existing.contains(&clip.id))
                .cloned(),
        );
        if let Some(id) = target.active {
            self.focus_midi_clip(id);
        }
        if self.midi_clip.is_none() {
            self.midi_clip = self.other_midi_clips.pop();
        }
        self.selected_midi = target
            .selected
            .iter()
            .copied()
            .filter(|id| self.midi_clips().any(|clip| clip.id == *id))
            .collect();
    }

    /// Mutates every MIDI clip matching `ids` and records a discrete edit diff when changed.
    pub(in crate::ui) fn change_midi_clips_by_ids(
        &mut self,
        ids: &[ClipId],
        mut mutate: impl FnMut(&mut MidiClip),
    ) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let before = self.midi_edit_draft(ids);
        let mut count = 0usize;
        for clip in self.midi_clips_mut().filter(|clip| ids.contains(&clip.id)) {
            mutate(clip);
            count += 1;
        }
        self.commit_midi_edit(before, ids);
        count
    }

    pub(in crate::ui) fn change_selected_midi(&mut self, mutate: impl Fn(&mut MidiClip)) -> usize {
        let ids = self.midi_edit_targets();
        self.change_midi_clips_by_ids(&ids, mutate)
    }

    pub(in crate::ui) fn delete_selected_midi(
        &mut self,
        ids: &[ClipId],
    ) -> Result<usize, &'static str> {
        let before = self.midi_edit_draft(ids);
        if before.clips.is_empty() {
            return Ok(0);
        }
        if before.clips.iter().any(|clip| clip.props.locked) {
            return Err("The selection contains locked MIDI clips");
        }
        let mut target = self.midi_edit_draft(&[]);
        target.selected.retain(|id| !ids.contains(id));
        self.apply_midi_edit(ids, &target);
        let count = before.clips.len();
        self.commit_midi_edit(before, &[]);
        Ok(count)
    }

    pub(in crate::ui) fn insert_midi_batch(&mut self, clips: Vec<MidiClip>) -> usize {
        let before = self.midi_edit_draft(&[]);
        let ids = clips.iter().map(|clip| clip.id).collect::<Vec<_>>();
        for clip in clips {
            self.insert_midi_clip(clip);
        }
        self.selected_midi = ids.clone();
        self.commit_midi_edit(before, &ids);
        ids.len()
    }

    pub(super) fn begin_midi_gesture(&mut self, ids: &[ClipId]) -> bool {
        let before = self.midi_edit_draft(ids);
        if before.clips.is_empty() || before.clips.iter().any(|clip| clip.props.locked) {
            return false;
        }
        self.midi_gesture = Some(before);
        true
    }

    pub(super) fn commit_midi_gesture(&mut self) -> bool {
        let Some(before) = self.midi_gesture.take() else {
            return false;
        };
        let ids = before.clips.iter().map(|clip| clip.id).collect::<Vec<_>>();
        self.commit_midi_edit(before, &ids);
        true
    }

    pub(super) fn rollback_midi_gesture(&mut self) -> bool {
        if let Some(before) = self.midi_gesture.take() {
            let ids = before.clips.iter().map(|clip| clip.id).collect::<Vec<_>>();
            self.apply_midi_edit(&ids, &before);
            return true;
        }
        false
    }

    pub(in crate::ui) fn cancel_midi_gesture(&mut self) -> bool {
        if self.clip_drag.is_some() {
            // A mixed move is one edit. Restore both kinds before dropping the group.
            self.restore_clip_drag_origin();
            self.end_clip_drag();
            true
        } else if self.trim_drag.is_some() || self.slip_drag.is_some() {
            if let Some(trim) = self.trim_drag.take() {
                trim.restore_audio(self);
            }
            if let Some(window) = self.slip_drag.take().and_then(|slip| slip.original_audio) {
                window.restore(self);
            }
            self.rollback_midi_gesture();
            self.end_clip_drag();
            true
        } else if let Some(selection) = self.midi_box.take() {
            self.selected_midi = selection.original;
            self.selected_audio = selection.original_audio;
            true
        } else {
            false
        }
    }

    pub(super) fn move_midi_group(
        &mut self,
        raw: f64,
        track: usize,
        tracks: &[Track],
    ) -> Option<usize> {
        let active = self.midi_clip.as_ref()?.id;
        let originals = &self.midi_gesture.as_ref()?.clips;
        let anchor = originals.iter().find(|clip| clip.id == active)?;
        let anchor_start = anchor.start_beat;
        let clip_delta = Self::clip_track_delta(tracks, anchor.track, track).unwrap_or(0);
        let earliest = originals
            .iter()
            .map(|clip| clip.start_beat)
            .reduce(f64::min)?;
        let minimum = anchor_start - earliest;
        let mapped: Option<HashMap<_, _>> = originals
            .iter()
            .map(|clip| {
                let index = Self::shift_clip_track(tracks, clip.track, clip_delta)?;
                Some((clip.id, (index, clip.start_beat - anchor_start)))
            })
            .collect();
        let geometry: HashMap<_, _> = mapped.unwrap_or_else(|| {
            originals
                .iter()
                .map(|clip| (clip.id, (clip.track, clip.start_beat - anchor_start)))
                .collect()
        });
        let start = self.magnet_start(raw.max(minimum)).max(minimum);
        for clip in self.midi_clips_mut() {
            if let Some(&(index, offset)) = geometry.get(&clip.id) {
                clip.track = index;
                clip.start_beat = start + offset;
            }
        }
        self.edit_beat = start;
        Some(track)
    }

    pub(in crate::ui) fn begin_midi_box(&mut self, position: Point<Pixels>, additive: bool) {
        self.focused_audio = None;
        let original = self.selected_midi.clone();
        let original_audio = self.selected_audio.clone();
        if !additive {
            self.selected_midi.clear();
            self.selected_audio.clear();
        }
        self.midi_box = Some(SelectionBox {
            step: self.region_step(false),
            origin: position,
            current: position,
            original,
            original_audio,
            moved: false,
            additive,
        });
    }

    pub(super) fn update_midi_box(&mut self, position: Point<Pixels>, height: f32) {
        let Some(selection) = &mut self.midi_box else {
            return;
        };
        selection.current = position;
        selection.moved |= (selection.origin.x - position.x).abs() >= px(3.0)
            || (selection.origin.y - position.y).abs() >= px(3.0);
        let Some(rect) = self.midi_box_bounds() else {
            return;
        };
        let bounds = self.lanes_bounds.get();
        let first = self
            .viewport
            .beat_at(f64::from(rect.left() - bounds.left()));
        let last = self
            .viewport
            .beat_at(f64::from(rect.right() - bounds.left()));
        let top = f32::from(rect.top() - bounds.top());
        let bottom = f32::from(rect.bottom() - bounds.top());
        let selection = self.midi_box.as_ref().unwrap();
        let mut ids = if selection.additive {
            selection.original.clone()
        } else {
            Vec::new()
        };
        for clip in self.midi_clips() {
            let row = match &self.layout {
                Some(layout) => layout.clip_row(clip.track, clip.id),
                None => self.row_at_y(clip.track as f32 * height, height),
            };
            if row.is_some_and(|row| intersects(row.top, row.top + row.height, top, bottom))
                && intersects(clip.start_beat, clip.end_beat(), first, last)
                && !ids.contains(&clip.id)
            {
                ids.push(clip.id);
            }
        }
        self.selected_midi = ids;
        let mut audio_ids = if selection.additive {
            selection.original_audio.clone()
        } else {
            Vec::new()
        };
        let bpm = self.tempo.bpm();
        for clip in self.clip.iter().chain(&self.other_audio_clips) {
            let row = match &self.layout {
                Some(layout) => layout.clip_row(clip.track, clip.id),
                None => self.row_at_y(clip.track as f32 * height, height),
            };
            if row.is_some_and(|row| intersects(row.top, row.top + row.height, top, bottom))
                && intersects(clip.start_beat, clip.end_beat(bpm), first, last)
                && !audio_ids.contains(&clip.id)
            {
                audio_ids.push(clip.id);
            }
        }
        self.selected_audio = audio_ids;
    }

    pub(super) fn midi_box_bounds(&self) -> Option<Bounds<Pixels>> {
        let selection = self.midi_box.as_ref().filter(|selection| selection.moved)?;
        let a = selection.origin;
        let b = selection.current;
        Some(Bounds::new(
            point(a.x.min(b.x), a.y.min(b.y)),
            size((a.x - b.x).abs(), (a.y - b.y).abs()),
        ))
    }

    pub(super) fn box_time_selection(&self) -> Option<(i64, i64)> {
        let drag = self.midi_box.as_ref().filter(|d| !d.additive && d.moved)?;
        let bounds = self.lanes_bounds();
        let x = |p: Point<Pixels>| {
            f64::from(p.x - bounds.left()).clamp(0., f64::from(bounds.size.width))
        };
        self.drag_range(x(drag.origin), x(drag.current), drag.step)
    }

    pub(super) fn finish_midi_box(&mut self) -> bool {
        let range = self.box_time_selection();
        let Some(selection) = self.midi_box.take() else {
            return false;
        };
        if !selection.additive {
            self.time_selection = range;
            if let Some(ticks) = range {
                self.edit_beat = super::loop_beats(ticks).0;
            }
        }
        if selection.moved {
            if let Some(id) = self.selected_midi.first().copied()
                && !self
                    .midi_clip
                    .as_ref()
                    .is_some_and(|clip| self.selected_midi.contains(&clip.id))
            {
                self.focus_midi_clip(id);
            }
            if let Some(id) = self.selected_audio.first().copied()
                && !self
                    .clip
                    .as_ref()
                    .is_some_and(|clip| self.selected_audio.contains(&clip.id))
            {
                self.activate_audio_clip_by_id(id, self.selected_midi.is_empty());
            } else if self.selected_midi.is_empty()
                && let Some(id) = self.clip.as_ref().map(|clip| clip.id)
                && self.selected_audio.contains(&id)
            {
                self.focused_audio = Some(id);
            }
        }
        selection.moved
    }

    pub(in crate::ui) fn shift_midi_selection(
        &mut self,
        current: usize,
        destination: usize,
        tracks: &[Track],
    ) -> Result<(), &'static str> {
        let Some(clip_delta) = Self::clip_track_delta(tracks, current, destination) else {
            return Err("The clips are locked or the selection does not fit on those tracks");
        };
        let ids = self.midi_edit_targets();
        let mut moves = Vec::new();
        for clip in self.midi_clips().filter(|clip| ids.contains(&clip.id)) {
            if clip.props.locked {
                return Err("The clips are locked or the selection does not fit on those tracks");
            }
            let Some(next) = Self::shift_clip_track(tracks, clip.track, clip_delta) else {
                return Err("The clips are locked or the selection does not fit on those tracks");
            };
            moves.push((clip.id, next));
        }
        self.change_selected_midi(|clip| {
            if let Some(&(_, next)) = moves.iter().find(|&&(id, _)| id == clip.id) {
                clip.track = next;
            }
        });
        Ok(())
    }
}
