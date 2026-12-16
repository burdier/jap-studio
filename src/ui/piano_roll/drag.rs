//! Dragging and box selection; musical snap on release, independent visual preview.
use super::RollDrag;
use crate::ui::DawApp;
use elevate::musical::{
    model::{NoteId, Pattern},
    time::PPQ,
};
use gpui::{Pixels, Point};

impl DawApp {
    pub(in crate::ui) fn drag_roll_to(&mut self, position: Point<Pixels>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let grid = self.piano_roll.grid.get();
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
            self.drag_roll_to(position);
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
        let step = self.piano_roll.resolution.ticks().0;
        let Some(drag) = self.piano_roll.drag.take() else {
            if had_stroke || had_control || had_span {
                self.commit_history_now(if had_stroke {
                    "Paint notes"
                } else {
                    "Edit MIDI expression"
                });
            }
            return;
        };
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.snap_guide.land(None);
            self.piano_roll.motion.borrow_mut().clear();
            self.piano_roll.push = None;
            self.piano_roll.push_error = None;
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let grid = self.piano_roll.grid.get();
        let resize = matches!(&drag, RollDrag::Length { .. });
        let duplicate = matches!(
            &drag,
            RollDrag::Move {
                duplicate: true,
                ..
            }
        );
        let moved_ids = match &drag {
            RollDrag::Move { notes, .. } | RollDrag::Length { notes, .. } => notes.clone(),
            RollDrag::Box { .. } => Vec::new(),
        };
        let original_for_dup = if duplicate {
            match &drag {
                RollDrag::Move { original, .. } => Some(original.clone()),
                _ => None,
            }
        } else {
            None
        };
        let replacement = match drag {
            RollDrag::Box {
                origin,
                current,
                erase,
                ..
            } => {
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
                return;
            }
            RollDrag::Move {
                origin,
                current,
                original,
                ..
            }
            | RollDrag::Length {
                origin,
                current,
                original,
                ..
            } => {
                let offset = current - origin;
                if offset.x.abs() < gpui::px(2.0) && (resize || offset.y.abs() < gpui::px(2.0)) {
                    if !resize && !duplicate && self.piano_roll.selected_notes.len() > 1 {
                        self.piano_roll.selected_notes =
                            self.piano_roll.selected.into_iter().collect();
                    }
                    self.piano_roll.snap_guide.land(None);
                    self.piano_roll.motion.borrow_mut().clear();
                    self.piano_roll.push = None;
                    self.piano_roll.push_error = None;
                    return;
                }
                let result = if let Some(error) = self.piano_roll.push_error.take() {
                    Err(error)
                } else if clip.pattern != original {
                    Err("Clip changed during drag".into())
                } else if let Some(push) = &mut self.piano_roll.push {
                    push.commit(&original, grid, offset, step as f64 / PPQ as f64)
                } else {
                    Err("Could not prepare push".into())
                };
                self.piano_roll.push = None;
                match result {
                    Ok(pattern) => Some(pattern),
                    Err(error) => {
                        self.piano_roll.hint = error;
                        None
                    }
                }
            }
        };
        // Commit always snaps to the grid: confirm the edge where it landed.
        let landed = replacement
            .as_ref()
            .and_then(|pattern| landed_edge(pattern, &moved_ids, resize));
        self.piano_roll.snap_guide.land(landed);
        if let Some(mut pattern) = replacement {
            if !resize && self.piano_roll.scale_lock {
                let scale = self.piano_roll.pitch_scale();
                let updates: Vec<_> = moved_ids
                    .iter()
                    .filter_map(|id| pattern.notes().iter().find(|n| n.id == *id))
                    .filter_map(|n| {
                        let snapped = scale.snap(n.pitch);
                        (snapped != n.pitch).then_some((n.id, snapped))
                    })
                    .collect();
                if !updates.is_empty()
                    && let Ok(snapped_pattern) = pattern.with_note_pitches(&updates)
                {
                    pattern = snapped_pattern;
                }
            }
            let mut new_selected: Option<Vec<NoteId>> = None;
            let mut new_muted = Vec::new();
            if let Some(orig) = original_for_dup {
                let moved_set: std::collections::HashSet<_> = moved_ids.iter().copied().collect();
                let mut merged = orig;
                let mut added = Vec::new();
                for note in pattern.notes().iter().filter(|n| moved_set.contains(&n.id)) {
                    if let Ok(new_id) =
                        merged.add_note_copy(note, note.start, note.duration, note.instrument)
                    {
                        if clip.muted_notes.contains(&note.id) {
                            new_muted.push(new_id);
                        }
                        added.push(new_id);
                    }
                }
                if !added.is_empty() {
                    pattern = merged;
                    new_selected = Some(added);
                }
            }
            self.piano_roll
                .motion
                .borrow_mut()
                .settle(&clip.pattern, &pattern, grid);
            if clip.pattern == pattern {
                return;
            }
            let ids = [clip.id];
            let before = self.timeline.midi_edit_draft(&ids);
            if let Some(clip) = self.timeline.midi_clip.as_mut() {
                clip.replace_pattern(pattern);
                clip.muted_notes.extend(new_muted);
            }
            self.timeline.commit_midi_edit(before, &ids);
            let action_label = if duplicate {
                "Duplicate notes"
            } else if resize {
                "Resize notes"
            } else {
                "Move notes"
            };
            if let Some(added) = new_selected {
                self.piano_roll.selected = added.first().copied();
                self.piano_roll.hint = format!("{} notes duplicated", added.len());
                self.piano_roll.selected_notes = added;
            }
            self.publish_clip_edit();
            self.commit_history_now(action_label);
        } else {
            self.piano_roll.motion.borrow_mut().clear();
        }
    }

    pub(in crate::ui) fn end_roll_drag(&mut self) {
        let flush_gesture = self.piano_roll.paint_stroke.is_some()
            || self.piano_roll.control_drag
            || self.piano_roll.lane_span.is_some();
        self.stop_roll_audition();
        self.piano_roll.snap_guide.clear();
        self.piano_roll.paint_stroke = None;
        self.piano_roll.control_drag = false;
        self.piano_roll.lane_span = None;
        self.piano_roll.drag = None;
        self.piano_roll.pitch_drag = None;
        self.piano_roll.push = None;
        self.piano_roll.push_error = None;
        self.piano_roll.ruler_drag = false;
        self.piano_roll.motion.borrow_mut().clear();
        if flush_gesture {
            self.commit_history_now("Edit MIDI notes");
        }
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
