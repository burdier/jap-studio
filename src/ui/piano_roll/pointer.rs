//! Pointer keeps selection/dragging; double-click creates or deletes a single note.
use super::RollTool;
use crate::ui::DawApp;
use elevate::musical::time::Tick;
use gpui::MouseDownEvent;

impl DawApp {
    pub(super) fn handle_roll_pointer(&mut self, event: &MouseDownEvent) -> bool {
        if self.piano_roll.tool != RollTool::Select || event.click_count != 2 {
            return false;
        }
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return false;
        };
        let grid = self.piano_roll.grid.get();
        let Some((tick, pitch)) = grid.pick(event.position, clip.pattern.length()) else {
            return false;
        };
        let hit = clip
            .notes()
            .iter()
            .rev()
            .find(|note| {
                grid.note_bounds(note.start, note.duration, note.pitch)
                    .contains(&event.position)
            })
            .map(|note| note.id);
        let ghost_clip_id = if hit.is_none() && self.piano_roll.ghost_notes {
            crate::ui::views::piano_roll::grid::find_ghost_clip_at(
                &grid,
                clip,
                &self.timeline.other_midi_clips,
                event.position,
            )
        } else {
            None
        };
        self.end_roll_drag();
        if let Some(id) = hit {
            self.delete_roll_notes(&[id]);
        } else if let Some(ghost_clip_id) = ghost_clip_id {
            self.select_roll_clip(ghost_clip_id);
        } else {
            self.insert_roll_note(tick, pitch, self.piano_roll.resolution.ticks());
        }
        true
    }

    pub(super) fn insert_roll_note(&mut self, tick: Tick, pitch: u8, length: Tick) {
        let step = self.piano_roll.resolution.ticks().0;
        self.insert_roll_note_at(Tick(tick.0 / step * step), pitch, length, false);
    }

    pub(super) fn insert_roll_note_at(&mut self, tick: Tick, pitch: u8, length: Tick, flat: bool) {
        let pitch = if self.piano_roll.scale_lock {
            self.piano_roll.pitch_scale().snap(pitch)
        } else {
            pitch
        };
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let start = tick.0;
        let duration = length.0.min(clip.pattern.length().0 - start);
        let instrument = self
            .tracks
            .get(clip.track)
            .and_then(|track| track.instrument)
            .unwrap_or(self.instrument.id());
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            if let Ok(id) = clip.edit_pattern(|pattern| {
                let id = pattern.add_note(instrument, tick, Tick(duration), pitch, 100)?;
                if flat {
                    pattern.set_flat_spelling(id, true)?;
                }
                Ok::<_, elevate::musical::model::EditError>(id)
            }) {
                self.piano_roll.selected = Some(id);
                self.piano_roll.selected_notes = vec![id];
                self.piano_roll.hint = "Note inserted".into();
            }
        }
        self.timeline.commit_midi_edit(before, &ids);
        self.publish_clip_edit();
        if self.piano_roll.paint_stroke.is_none() {
            self.commit_history_now("Add note");
        }
        if self.player.is_none() {
            self.audition_roll_pitch(pitch);
        }
    }
}
