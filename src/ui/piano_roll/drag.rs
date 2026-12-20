//! Dragging and box selection; snapped playback follows the gesture until release.
use super::{PianoRoll, RollDrag};
use crate::ui::DawApp;
use elevate::musical::{
    clip::MidiClip,
    model::{NoteId, Pattern},
    scale::PitchScale,
    time::PPQ,
};
use gpui::{Pixels, Point};

impl DawApp {
    pub(in crate::ui) fn drag_roll_to(&mut self, position: Point<Pixels>) {
        self.update_roll_position(self.piano_roll.drag_position(position));
        if (self.player.is_some()
            || self.file_playback.is_some()
            || self.piano_roll.score.dragging())
            && self
                .piano_roll
                .update_drag_preview(self.timeline.midi_clip.as_ref())
        {
            self.publish_roll_preview();
        }
    }

    fn update_roll_position(&mut self, position: Point<Pixels>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let grid = self.piano_roll.drag_grid();
        match self.piano_roll.drag.as_mut() {
            Some(RollDrag::Box {
                origin,
                current,
                additive,
                ..
            }) => {
                *current = position;
                let left = origin.x.min(position.x);
                let right = origin.x.max(position.x);
                let top = origin.y.min(position.y);
                let bottom = origin.y.max(position.y);
                let additive_set: std::collections::HashSet<_> = additive.iter().copied().collect();
                self.piano_roll.selected_notes = additive
                    .iter()
                    .copied()
                    .chain(
                        clip.notes()
                            .iter()
                            .filter(|note| {
                                !additive_set.contains(&note.id) && {
                                    let bounds =
                                        grid.note_bounds(note.start, note.duration, note.pitch);
                                    bounds.left() <= right
                                        && bounds.right() >= left
                                        && bounds.top() <= bottom
                                        && bounds.bottom() >= top
                                }
                            })
                            .map(|note| note.id),
                    )
                    .collect();
                self.piano_roll.selected = self.piano_roll.selected_notes.first().copied();
                return;
            }
            Some(RollDrag::Move {
                origin,
                current,
                original,
                notes,
                ..
            }) => {
                *current = position;
                if self.player.is_none()
                    && let Some(first_id) = notes.first().copied()
                    && let Some(base_note) = original.notes().iter().find(|n| n.id == first_id)
                {
                    let delta =
                        (-(f32::from(position.y - origin.y) / grid.row_height).round()) as i32;
                    let raw = (i32::from(base_note.pitch) + delta).clamp(0, 127) as u8;
                    let target_pitch = if self.piano_roll.scale_lock {
                        self.piano_roll.pitch_scale().snap(raw)
                    } else {
                        raw
                    };
                    self.audition_roll_pitch(target_pitch);
                }
            }
            Some(RollDrag::Length { current, .. }) => {
                *current = position;
            }
            None => {}
        }
        self.update_roll_push();
    }

    pub(in crate::ui) fn finish_roll_drag(&mut self, position: Point<Pixels>) {
        if self.piano_roll.drag.is_some() {
            self.update_roll_position(self.piano_roll.drag_position(position));
        }
        self.stop_roll_audition();
        if std::mem::take(&mut self.piano_roll.ruler_drag) {
            self.seek_roll_to(position, true);
            return;
        }
        if self.finish_roll_pitch() {
            return;
        }
        let had_stroke = self.piano_roll.paint_stroke.take().is_some();
        let had_control = std::mem::take(&mut self.piano_roll.control_drag);
        let had_span = self.piano_roll.lane_span.take().is_some();
        if self.piano_roll.drag.is_none() {
            if had_stroke || had_control || had_span {
                self.commit_history_now(if had_stroke {
                    "Paint notes"
                } else {
                    "Edit MIDI expression"
                });
            }
            return;
        }
        let had_preview = self.piano_roll.drag_preview().is_some();
        self.piano_roll
            .update_drag_preview(self.timeline.midi_clip.as_ref());
        self.piano_roll.score.drag = None;
        if !self.commit_roll_drag() && had_preview {
            self.publish_roll_preview();
        }
    }

    fn commit_roll_drag(&mut self) -> bool {
        let Some(drag) = self.piano_roll.drag.take() else {
            return false;
        };
        if let RollDrag::Box {
            origin,
            current,
            erase,
            ..
        } = drag
        {
            if erase
                && ((current.x - origin.x).abs() >= gpui::px(2.0)
                    || (current.y - origin.y).abs() >= gpui::px(2.0))
            {
                self.delete_roll_selection();
            } else {
                self.piano_roll.hint = format!(
                    "{} notes selected · Delete: remove",
                    self.piano_roll.selected_notes.len()
                );
            }
            return false;
        }
        let preview = self.piano_roll.push.take().and_then(|push| push.playback);
        if let Some(error) = self.piano_roll.push_error.take() {
            self.piano_roll.hint = error;
        }
        let Some(edit) = preview else {
            if let RollDrag::Move {
                origin,
                current,
                duplicate: false,
                ..
            } = drag
                && below_threshold(current - origin, false)
                && self.piano_roll.selected_notes.len() > 1
            {
                self.piano_roll.selected_notes = self.piano_roll.selected.into_iter().collect();
            }
            self.piano_roll.snap_guide.land(None);
            self.piano_roll.motion.borrow_mut().clear();
            return false;
        };
        let Some(clip) = &self.timeline.midi_clip else {
            return false;
        };
        let resize = matches!(drag, RollDrag::Length { .. });
        let moved_ids = match &drag {
            RollDrag::Move { notes, .. } | RollDrag::Length { notes, .. } => notes,
            RollDrag::Box { .. } => unreachable!(),
        };
        let landed = landed_edge(&edit.clip.pattern, moved_ids, resize);
        self.piano_roll.snap_guide.land(landed);
        self.piano_roll.motion.borrow_mut().settle(
            &clip.pattern,
            &edit.clip.pattern,
            self.piano_roll.grid.get(),
        );
        if clip.pattern == edit.clip.pattern {
            return false;
        }
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(edit.clip.pattern);
            clip.muted_notes.extend(
                edit.added
                    .iter()
                    .copied()
                    .filter(|id| edit.clip.muted_notes.contains(id)),
            );
        }
        self.timeline.commit_midi_edit(before, &ids);
        let label = if !edit.added.is_empty() {
            self.piano_roll.selected = edit.added.first().copied();
            self.piano_roll.hint = format!("{} notes duplicated", edit.added.len());
            self.piano_roll.selected_notes = edit.added;
            "Duplicate notes"
        } else if resize {
            "Resize notes"
        } else {
            "Move notes"
        };
        self.publish_clip_edit();
        self.commit_history_now(label);
        true
    }

    pub(in crate::ui) fn end_roll_drag(&mut self) {
        self.finish_chord_accent();
        let flush_gesture = self.piano_roll.paint_stroke.is_some()
            || self.piano_roll.control_drag
            || self.piano_roll.lane_span.is_some();
        self.stop_roll_audition();
        let had_preview = self.piano_roll.drag_preview().is_some();
        self.piano_roll.clear_drag();
        if had_preview {
            self.publish_roll_preview();
        }
        if flush_gesture {
            self.commit_history_now("Edit MIDI notes");
        }
    }
}

fn below_threshold(offset: Point<Pixels>, resize: bool) -> bool {
    offset.x.abs() < gpui::px(2.0) && (resize || offset.y.abs() < gpui::px(2.0))
}

pub(super) struct DragPreview {
    target: (i64, i32, Option<PitchScale>),
    clip: MidiClip,
    added: Vec<NoteId>,
}

impl PianoRoll {
    pub(in crate::ui) fn clear_drag(&mut self) {
        self.snap_guide.clear();
        self.paint_stroke = None;
        self.control_drag = false;
        self.accent_drag = None;
        self.lane_span = None;
        self.drag = None;
        self.score.drag = None;
        self.pitch_drag = None;
        self.push = None;
        self.push_error = None;
        self.ruler_drag = false;
        self.motion.borrow_mut().clear();
    }

    pub(in crate::ui) fn playback_clip<'a>(&'a self, clip: &'a MidiClip) -> &'a MidiClip {
        self.drag_preview()
            .filter(|edit| edit.id == clip.id)
            .unwrap_or(clip)
    }

    pub(in crate::ui) fn drag_preview(&self) -> Option<&MidiClip> {
        self.push.as_ref()?.playback.as_ref().map(|edit| &edit.clip)
    }

    /// Cache the exact edit that mouse-up will consume. Motion between two
    /// snap points updates the drawing without queuing another audio plan.
    pub(in crate::ui) fn update_drag_preview(&mut self, clip: Option<&MidiClip>) -> bool {
        let step = self.drag_step() as f64 / PPQ as f64;
        let grid = self.drag_grid();
        let scale = self.scale_lock.then(|| self.pitch_scale());
        let Some(push) = self.push.as_mut() else {
            return false;
        };
        let Some(clip) = clip else {
            return push.playback.take().is_some();
        };
        let (offset, original, ids, resize, duplicate) = match self.drag.as_ref() {
            Some(RollDrag::Move {
                origin,
                current,
                original,
                notes,
                duplicate,
            }) => (*current - *origin, original, notes, false, *duplicate),
            Some(RollDrag::Length {
                origin,
                current,
                original,
                notes,
            }) => (*current - *origin, original, notes, true, false),
            _ => return push.playback.take().is_some(),
        };
        if self.push_error.is_some() || below_threshold(offset, resize) {
            return push.playback.take().is_some();
        }
        if clip.props.locked
            || clip.pattern != *original
            || push
                .playback
                .as_ref()
                .is_some_and(|edit| edit.clip.id != clip.id)
        {
            self.push_error = Some(
                if clip.props.locked {
                    "Clip locked"
                } else {
                    "Clip changed during drag"
                }
                .into(),
            );
            return push.playback.take().is_some();
        }
        let (delta, pitch) = push.parameters(grid, offset, step);
        let target = (delta.round() as i64, pitch, scale);
        if push
            .playback
            .as_ref()
            .is_some_and(|edit| edit.target == target)
        {
            return false;
        }
        let mut pattern = match push.snapped_pattern(original, delta, pitch) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.hint = error;
                return push.playback.take().is_some();
            }
        };
        let selected: std::collections::HashSet<_> = ids.iter().copied().collect();
        if !resize && let Some(scale) = scale {
            let updates: Vec<_> = pattern
                .notes()
                .iter()
                .filter(|note| selected.contains(&note.id))
                .filter_map(|note| {
                    let snapped = scale.snap(note.pitch);
                    (snapped != note.pitch).then_some((note.id, snapped))
                })
                .collect();
            if !updates.is_empty()
                && let Ok(snapped) = pattern.with_note_pitches(&updates)
            {
                pattern = snapped;
            }
        }
        let mut projected = clip.clone();
        let mut added = Vec::new();
        if duplicate {
            let mut merged = original.clone();
            for note in pattern
                .notes()
                .iter()
                .filter(|note| selected.contains(&note.id))
            {
                if let Ok(id) =
                    merged.add_note_copy(note, note.start, note.duration, note.instrument)
                {
                    if clip.muted_notes.contains(&note.id) {
                        projected.muted_notes.insert(id);
                    }
                    added.push(id);
                }
            }
            pattern = merged;
        }
        if pattern == *original {
            return push.playback.take().is_some();
        }
        projected.replace_pattern(pattern);
        let changed = push.playback.as_ref().map_or(clip, |edit| &edit.clip) != &projected;
        push.playback = Some(DragPreview {
            target,
            clip: projected,
            added,
        });
        changed
    }
}

/// Start (move) or end (resize) of the note group after commit, in beats.
fn landed_edge(pattern: &Pattern, ids: &[NoteId], resize: bool) -> Option<f64> {
    let notes = pattern.notes().iter().filter(|note| ids.contains(&note.id));
    let tick = if resize {
        notes.map(|note| note.start.0 + note.duration.0).max()
    } else {
        notes.map(|note| note.start.0).min()
    }?;
    Some(tick as f64 / PPQ as f64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::piano_roll::{geometry::Grid, push::PushGesture};
    use elevate::musical::{model::InstrumentId, time::Tick};
    use gpui::{point, px};

    #[test]
    fn held_drag_replaces_the_old_tick_without_editing_the_clip() {
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let id = pattern
            .add_note(InstrumentId(1), Tick(0), Tick(PPQ / 4), 60, 90)
            .unwrap();
        let clip = MidiClip::new("Roll", 0, 0.0, pattern.clone());
        let mut roll = PianoRoll::default();
        roll.grid.set(Grid {
            pixels_per_beat: 100.0,
            row_height: 10.0,
            ..Default::default()
        });
        let drag = RollDrag::Move {
            origin: Point::default(),
            current: point(px(100.0), px(-20.0)),
            original: pattern,
            notes: vec![id],
            duplicate: false,
        };
        roll.push = Some(PushGesture::new(&drag).unwrap());
        roll.drag = Some(drag);
        assert!(roll.update_drag_preview(Some(&clip)));
        let plan = roll.playback_clip(&clip).playback_pattern();
        assert_eq!(plan.notes().len(), 1);
        assert_eq!(
            (plan.notes()[0].start, plan.notes()[0].pitch),
            (Tick(PPQ), 62)
        );
        assert_eq!(clip.notes()[0].start, Tick(0));
        assert!(!roll.update_drag_preview(Some(&clip)));
        if let Some(RollDrag::Move { current, .. }) = &mut roll.drag {
            *current = Point::default();
        }
        assert!(roll.update_drag_preview(Some(&clip)));
        assert_eq!(roll.playback_clip(&clip), &clip);
    }
}
