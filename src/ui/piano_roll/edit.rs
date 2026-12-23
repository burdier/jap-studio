//! Piano roll MIDI operations; buttons, keys, and canvas call these controllers.
use super::{RollDrag, RollTool, geometry::Grid};
use crate::ui::DawApp;
use elevate::musical::{
    model::{NoteEvent, NoteId},
    time::PPQ,
};
use gpui::{Pixels, Point};

impl DawApp {
    pub(in crate::ui) fn step_roll_clip(&mut self, direction: i32) {
        let Some(active) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let active_id = active.id;
        let mut order: Vec<_> = self
            .timeline
            .other_midi_clips
            .iter()
            .chain(self.timeline.midi_clip.iter())
            .map(|clip| (clip.id, clip.track, clip.start_beat))
            .collect();
        if order.len() < 2 {
            return;
        }
        order.sort_by(|a, b| {
            a.1.cmp(&b.1)
                .then_with(|| a.2.total_cmp(&b.2))
                .then_with(|| a.0.value().cmp(&b.0.value()))
        });
        let Some(current) = order.iter().position(|entry| entry.0 == active_id) else {
            return;
        };
        let next = (current as i32 + direction).rem_euclid(order.len() as i32) as usize;
        self.select_roll_clip(order[next].0);
    }

    pub(in crate::ui) fn edit_roll_at(&mut self, position: Point<Pixels>) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let grid = self.piano_roll.grid.get();
        if self.piano_roll.velocities
            && grid.velocity.size.height > gpui::px(0.0)
            && position.y >= grid.velocity.top()
            && position.y <= grid.velocity.bottom()
        {
            if position.x < grid.notes.left() {
                if position.y >= grid.velocity.top() + gpui::px(21.0)
                    && position.y <= grid.velocity.top() + gpui::px(38.0)
                {
                    self.piano_roll.lane_contour = self.piano_roll.lane_contour.next();
                    self.piano_roll.hint = format!(
                        "Lane contour: {} · Alt+drag draws a ramp/curve/wave across stems",
                        self.piano_roll.lane_contour.label()
                    );
                    return;
                }
                let current_index = super::lane::LANE_MENU_ITEMS
                    .iter()
                    .position(|item| item.lane == self.piano_roll.active_lane)
                    .unwrap_or(0);
                self.piano_roll.lane_menu = Some(super::lane::RollLaneMenu {
                    position,
                    selected: current_index,
                });
                return;
            }
            if self.piano_roll.active_lane.controller().is_some() {
                self.edit_roll_control_at(position);
                return;
            }
            let x = f32::from(position.x);
            let targets = lane_targets(
                &grid,
                clip.notes(),
                &self.piano_roll.selected_notes,
                x,
                None,
            );
            if !targets.is_empty() {
                let lane_h = (f32::from(grid.velocity.size.height) - 16.0).max(1.0);
                let frac =
                    ((f32::from(grid.velocity.bottom() - position.y)) / lane_h).clamp(0.0, 1.0);
                let lane = self.piano_roll.active_lane;
                if let Some(property) = lane.note_property() {
                    if clip.props.locked {
                        self.piano_roll.hint = "Clip locked".into();
                        return;
                    }
                    let value = property.value_at_fraction(frac);
                    if let Some(clip) = self.timeline.midi_clip.as_mut() {
                        clip.edit_pattern(|pattern| {
                            for &(id, _) in &targets {
                                let _ = pattern.set_note_property(id, property, value);
                            }
                        });
                    }
                    self.publish_clip_edit();
                    if !self.piano_roll.control_drag {
                        self.commit_history_now("Edit note property");
                    }
                    self.piano_roll.hint =
                        format!("{}: {}", lane.label(), lane.format_value(frac),);
                }
                return;
            }
        }
        self.piano_roll.lane_menu = None;
        let Some((tick, pitch)) = self
            .piano_roll
            .grid
            .get()
            .pick(position, clip.pattern.length())
        else {
            return;
        };
        let grid = self.piano_roll.grid.get();
        let locked = clip.props.locked;
        let hit_info = clip
            .notes()
            .iter()
            .rev()
            .find(|note| {
                grid.note_bounds(note.start, note.duration, note.pitch)
                    .contains(&position)
            })
            .map(|note| {
                (
                    note.id,
                    note.pitch,
                    note.duration.0,
                    grid.note_bounds(note.start, note.duration, note.pitch),
                )
            });
        let hit_id = hit_info.map(|(id, _, _, _)| id);
        self.piano_roll.selected = hit_id;
        if matches!(
            self.piano_roll.tool,
            RollTool::Select | RollTool::Box | RollTool::EraseRegion | RollTool::Length
        ) {
            if matches!(self.piano_roll.tool, RollTool::Box | RollTool::EraseRegion)
                || hit_info.is_none()
            {
                self.piano_roll.selected_notes.clear();
                self.piano_roll.selected = None;
                self.piano_roll.drag = Some(RollDrag::Box {
                    origin: position,
                    current: position,
                    erase: self.piano_roll.tool == RollTool::EraseRegion,
                    additive: Vec::new(),
                });
            } else if let Some((id, note_pitch, note_duration, bounds)) = hit_info {
                if locked {
                    self.piano_roll.selected_notes = vec![id];
                    self.piano_roll.hint = "Clip locked".into();
                    return;
                }
                if !self.piano_roll.selected_notes.contains(&id) {
                    self.piano_roll.selected_notes = vec![id];
                }
                let edge = grid
                    .axis()
                    .edge_beats(7.0, note_duration as f64 / PPQ as f64)
                    * f64::from(grid.pixels_per_beat);
                let on_right_edge = f64::from(f32::from(bounds.right() - position.x)) <= edge;
                let Some(original) = self
                    .timeline
                    .midi_clip
                    .as_ref()
                    .map(|clip| clip.pattern.clone())
                else {
                    return;
                };
                self.piano_roll.drag = Some(
                    if self.piano_roll.tool == RollTool::Length || on_right_edge {
                        RollDrag::Length {
                            origin: position,
                            current: position,
                            original,
                            notes: self.piano_roll.selected_notes.clone(),
                        }
                    } else {
                        RollDrag::Move {
                            origin: position,
                            current: position,
                            original,
                            notes: self.piano_roll.selected_notes.clone(),
                            duplicate: false,
                        }
                    },
                );
                if self.player.is_none() {
                    if (clip.dynamics_active() || clip.groove_active())
                        && let Some(n) = clip.notes().iter().find(|n| n.id == id)
                    {
                        self.audition_roll_note(note_pitch, clip.audition_velocity(n));
                    } else {
                        self.audition_roll_pitch(note_pitch);
                    }
                }
            }
            return;
        }
        self.piano_roll.selected_notes = hit_id.into_iter().collect();
        if locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        if matches!(self.piano_roll.tool, RollTool::Draw | RollTool::Paint) && hit_id.is_none() {
            self.insert_roll_note(tick, pitch, self.piano_roll.draw_length.ticks());
            return;
        }
        if self.piano_roll.tool == RollTool::Erase {
            if let Some(id) = hit_id {
                self.delete_roll_notes(&[id]);
            }
            return;
        }
        let Some(clip) = self.timeline.midi_clip.as_mut() else {
            return;
        };
        let mut changed = false;
        match self.piano_roll.tool {
            RollTool::Paint => {
                if let Some(id) = hit_id {
                    let _ = clip.edit_pattern(|pattern| pattern.set_velocity(id, 100));
                    self.piano_roll.hint = "Velocity: 100".into();
                    changed = true;
                }
            }
            RollTool::Mute => {
                if let Some(id) = hit_id {
                    clip.detach_drum_link();
                    if !clip.muted_notes.insert(id) {
                        clip.muted_notes.remove(&id);
                    }
                    self.piano_roll.hint = "Note mute toggled".into();
                    changed = true;
                }
            }
            _ => {}
        }
        if changed {
            self.publish_clip_edit();
            if self.piano_roll.paint_stroke.is_none() {
                self.commit_history_now("Edit note");
            }
        }
    }

    /// Uses the same picking geometry as drag start.
    pub(in crate::ui) fn hover_roll_at(&mut self, position: Point<Pixels>) -> bool {
        let grid = self.piano_roll.grid.get();
        let hit = self.timeline.midi_clip.as_ref().and_then(|clip| {
            if !grid.notes.contains(&position) {
                return None;
            }
            clip.notes().iter().rev().find_map(|note| {
                let bounds = grid.note_bounds(note.start, note.duration, note.pitch);
                if !bounds.contains(&position) {
                    return None;
                }
                let edge = grid
                    .axis()
                    .edge_beats(7.0, note.duration.0 as f64 / PPQ as f64)
                    * f64::from(grid.pixels_per_beat);
                let resize = f64::from(f32::from(bounds.right() - position.x)) <= edge;
                Some((note.id, resize))
            })
        });
        let next_note = hit.map(|(id, _)| id);
        let next_edge = hit.is_some_and(|(_, resize)| resize);
        let changed = self.piano_roll.hovered_note != next_note
            || self.piano_roll.hovered_resize_edge != next_edge;
        self.piano_roll.hovered_note = next_note;
        self.piano_roll.hovered_resize_edge = next_edge;
        changed
    }
}

/// A point edits the nearest attack, a ramp edits each attack in its span.
/// Within each chord, an explicit selection takes precedence over its siblings.
pub(super) fn lane_targets(
    grid: &Grid,
    notes: &[NoteEvent],
    selected: &[NoteId],
    x0: f32,
    ramp_end: Option<f32>,
) -> Vec<(NoteId, f32)> {
    // Use the dot center from paint_note_contour and paint_velocity_stem.
    let stem = |note: &NoteEvent| {
        f32::from(
            grid.note_bounds(note.start, note.duration, note.pitch)
                .left()
                + gpui::px(7.5),
        )
    };
    let margin = if ramp_end.is_some() { 4.0 } else { 14.0 };
    let x1 = ramp_end.unwrap_or(x0);
    let left = (x0 - margin).max(f32::from(grid.velocity.left()));
    let right = (x1 + margin).min(f32::from(grid.velocity.right()));
    if left > right {
        return Vec::new();
    }
    // Pattern is sorted by start tick. A held note's body is never a lane target.
    let first = notes.partition_point(|n| stem(n) < left);
    let end = notes.partition_point(|n| stem(n) <= right);
    let mut hits = &notes[first..end];
    if x0 == x1 {
        hits = hits
            .chunk_by(|a, b| a.start == b.start)
            .min_by(|a, b| {
                (stem(&a[0]) - x0)
                    .abs()
                    .total_cmp(&(stem(&b[0]) - x0).abs())
            })
            .unwrap_or_default();
    }
    let mut targets = Vec::new();
    for chord in hits.chunk_by(|a, b| a.start == b.start) {
        let x = stem(&chord[0]);
        let targeted = chord.len() > 1 && chord.iter().any(|n| selected.contains(&n.id));
        for note in chord {
            if !targeted || selected.contains(&note.id) {
                targets.push((note.id, x));
            }
        }
    }
    targets
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        model::{InstrumentId, Pattern},
        time::Tick,
    };
    use gpui::{Bounds, point, px, size};

    #[test]
    fn lane_edits_respect_attack_positions_and_partial_chord_selection() {
        let grid = Grid::new(
            Bounds::new(point(px(0.), px(0.)), size(px(496.), px(300.))),
            4.,
            true,
            Default::default(),
        );
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let mut add = |at, length, pitch| {
            pattern
                .add_note(InstrumentId(1), Tick(at), Tick(length), pitch, 90)
                .unwrap()
        };
        let bass = add(0, 4 * PPQ, 36);
        let lower = add(PPQ, PPQ / 4, 64);
        let upper = add(PPQ, PPQ / 4, 67);
        let next = add(PPQ + PPQ / 8, PPQ / 4, 71);
        let x = f32::from(grid.x(1.0)) + 9.5;
        let target = |ids: &[NoteId], from, to| {
            lane_targets(&grid, pattern.notes(), ids, from, to)
                .into_iter()
                .map(|(id, _)| id)
                .collect::<Vec<_>>()
        };
        assert_eq!(target(&[bass], x, None), vec![lower, upper]);
        assert_eq!(target(&[bass, upper, next], x, None), vec![upper]);
        assert_eq!(
            target(&[bass, upper, next], x, Some(x + 12.5)),
            vec![upper, next]
        );
        assert!(target(&[bass], x + 100.0, None).is_empty());
        assert!(target(&[], x - 10.0, Some(x - 10.0)).is_empty());
    }
}
