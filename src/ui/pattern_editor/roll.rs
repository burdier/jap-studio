//! Lightweight roll gestures on the piece's notes, referenced in the original pattern.
use super::PatternAction;
use crate::ui::{
    DawApp,
    piano_roll::{
        ContourShape, RollLane, RollTool,
        geometry::{FIRST_PITCH, Grid, LAST_PITCH},
        navigation::RollViewport,
    },
    time_grid::TimeSpan,
};
use elevate::musical::{
    drums::{DrumPatternId, DrumPiece, DrumSession},
    grid::NoteGrid,
    model::{InstrumentId, NoteEvent, NoteId, Pattern},
    time::{PPQ, Tick},
};
use gpui::{Pixels, Point, px};
use std::{borrow::Cow, cell::Cell, rc::Rc};

#[derive(Default)]
pub(in crate::ui) struct DrumRoll {
    pub piece: Option<InstrumentId>,
    pub selected: Option<NoteId>,
    pub viewport: RollViewport,
    pub snap: NoteGrid,
    pub keyboard_key: Option<u8>,
    pub hovered: Option<NoteId>,
    pub resize_hover: bool,
    pub tool: RollTool,
    pub lane: RollLane,
    pub contour: ContourShape,
    pub hide_lane: bool,
    pub grid: Rc<Cell<Grid>>,
    drag: Option<DrumRollDrag>,
    pub preview: Option<NoteEvent>,
}

#[derive(Clone)]
enum DrumRollDrag {
    Velocity(NoteId),
    Note {
        pattern: DrumPatternId,
        origin: Point<Pixels>,
        note: NoteEvent,
        resize: bool,
    },
}

pub(super) fn move_note(pattern: &mut Pattern, note: NoteEvent) -> Result<(), String> {
    let mut notes = pattern.notes().to_vec();
    let current = notes
        .iter_mut()
        .find(|current| current.id == note.id)
        .ok_or("Note no longer exists")?;
    *current = note;
    *pattern = pattern
        .with_notes(notes, pattern.next_id())
        .map_err(|error| error.to_string())?;
    Ok(())
}

impl super::PatternEditor {
    pub(in crate::ui) fn playback_session(&self) -> Result<Cow<'_, DrumSession>, String> {
        let mut session = Cow::Borrowed(&self.session);
        if let Some(DrumRollDrag::Note { pattern, note, .. }) = &self.roll.drag
            && let Some(edit) = &self.roll.preview
            && *pattern == self.session.active
            && note != edit
            && self.pattern().notes().contains(note)
        {
            move_note(
                &mut session.to_mut().active_pattern_mut().notes,
                edit.clone(),
            )?;
        }
        Ok(session)
    }
}

impl DrumRoll {
    pub(in crate::ui) fn dragging(&self) -> bool {
        self.drag.is_some() || self.keyboard_key.is_some()
    }

    pub(super) fn focus(&mut self, piece: &DrumPiece, pattern: &Pattern) {
        self.piece = Some(piece.id);
        self.reset_selection();
        self.fit(piece, pattern);
    }

    pub(in crate::ui) fn fit(&mut self, piece: &DrumPiece, pattern: &Pattern) {
        let root = piece.base_note();
        let (low, high) = pattern
            .notes()
            .iter()
            .filter(|note| note.instrument == piece.id)
            .fold((root, root), |(low, high), note| {
                (low.min(note.pitch), high.max(note.pitch))
            });
        let low = f32::from(low.saturating_sub(3));
        let high = f32::from((high + 3).min(127));
        let visible = (high - low + 1.0).max(17.0);
        self.viewport = RollViewport {
            top_pitch: (f32::from(root) + 8.0)
                .max(high)
                .min(low + visible - 1.0)
                .clamp(visible - 1.0, 127.0),
            vertical_zoom: f32::from(LAST_PITCH - FIRST_PITCH + 1) / visible,
            ..Default::default()
        };
        self.grid.set(Grid::default());
    }

    pub(in crate::ui) fn reset_selection(&mut self) {
        self.selected = None;
        self.hovered = None;
        self.resize_hover = false;
        self.clear_drag();
    }

    pub(in crate::ui) fn clear_drag(&mut self) {
        self.keyboard_key = None;
        self.drag = None;
        self.preview = None;
    }
}

#[cfg(feature = "p2p")]
impl super::PatternEditor {
    pub(in crate::ui) fn dragged_drum_step(
        &self,
    ) -> Option<crate::collaboration::live::DrumStepPresence> {
        let note = match self.roll.drag.as_ref()? {
            DrumRollDrag::Note { pattern, .. } if *pattern == self.session.active => {
                self.roll.preview.as_ref()?
            }
            DrumRollDrag::Velocity(id) => self.pattern().notes().iter().find(|n| n.id == *id)?,
            _ => return None,
        };
        Some(crate::collaboration::live::DrumStepPresence {
            pattern: self.session.active.0,
            piece: note.instrument.0,
            tick: note.start.0,
            pitch: note.pitch,
        })
    }
}

impl DawApp {
    pub(in crate::ui) fn drum_roll_hit(&self, at: Point<Pixels>) -> Option<(NoteId, bool)> {
        let editor = &self.pattern_editor;
        let piece = editor.roll.piece?;
        let grid = editor.roll.grid.get();
        if !grid.notes.contains(&at) {
            return None;
        }
        editor
            .pattern()
            .notes()
            .iter()
            .rev()
            .filter(|n| n.instrument == piece)
            .find_map(|n| {
                let rect = grid.note_bounds(n.start, n.duration, n.pitch);
                rect.contains(&at).then(|| {
                    (
                        n.id,
                        at.x >= rect.right() - (rect.size.width / 3.0).min(px(7.))
                            && rect.size.width >= px(9.),
                    )
                })
            })
    }

    pub(in crate::ui) fn hover_drum_note(&mut self, at: Point<Pixels>) -> bool {
        let hit = self.drum_roll_hit(at);
        let roll = &mut self.pattern_editor.roll;
        let change = (
            hit.map(|h| h.0),
            hit.is_some_and(|h| h.1) || roll.tool == RollTool::Length,
        );
        if (roll.hovered, roll.resize_hover) == change {
            return false;
        }
        (roll.hovered, roll.resize_hover) = change;
        true
    }

    pub(in crate::ui) fn erase_drum_note(&mut self, at: Point<Pixels>) {
        if let Some((id, _)) = self.drum_roll_hit(at) {
            self.apply_pattern_action(PatternAction::DeleteNote(id));
        }
    }

    pub(in crate::ui) fn begin_drum_roll_input(&mut self, position: Point<Pixels>, clicks: usize) {
        let target = self.drum_roll_hit(position);
        let editor = &mut self.pattern_editor;
        let Some(piece) = editor.roll.piece else {
            return;
        };
        let grid = editor.roll.grid.get();
        let length = editor.pattern().length();
        let mut notes = editor
            .pattern()
            .notes()
            .iter()
            .filter(|note| note.instrument == piece);

        if grid.velocity.contains(&position) && grid.velocity.size.height > px(16.0) {
            let target = notes
                .filter_map(|note| {
                    let bounds = grid.note_bounds(note.start, note.duration, note.pitch);
                    let distance = (position.x - (bounds.left() + px(7.5))).abs();
                    (distance <= px(9.0)).then_some((distance, note.id))
                })
                .min_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, id)| id);
            if let Some(id) = target {
                editor.roll.selected = Some(id);
                editor.roll.drag = Some(DrumRollDrag::Velocity(id));
                self.move_drum_roll_input(position);
            }
            return;
        }

        let Some((at, pitch)) = grid.pick(position, length) else {
            return;
        };
        let hit = notes.find(|n| Some(n.id) == target.map(|h| h.0)).cloned();
        editor.roll.selected = hit.as_ref().map(|note| note.id);
        if let Some(note) = hit {
            if editor.roll.tool == RollTool::Erase
                || (clicks == 2 && editor.roll.tool == RollTool::Select)
            {
                self.apply_pattern_action(PatternAction::DeleteNote(note.id));
            } else {
                let resize = editor.roll.tool == RollTool::Length || target.is_some_and(|h| h.1);
                let pitch = note.pitch;
                let velocity = note.velocity;
                editor.roll.drag = Some(DrumRollDrag::Note {
                    pattern: editor.session.active,
                    origin: position,
                    note,
                    resize,
                });
                if !resize {
                    self.trigger_drum_audition(piece, pitch, velocity);
                }
            }
        } else if editor.roll.tool == RollTool::Draw
            || (clicks == 2 && editor.roll.tool == RollTool::Select)
        {
            let step = editor.roll.snap.ticks().0;
            let at = Tick(at.0 / step * step);
            self.apply_pattern_action(PatternAction::InsertNote {
                piece,
                at,
                duration: Tick(step.min(length.0 - at.0)),
                pitch,
            });
            self.trigger_drum_audition(piece, pitch, 100);
        }
    }

    pub(in crate::ui) fn move_drum_roll_input(&mut self, position: Point<Pixels>) -> bool {
        let editor = &mut self.pattern_editor;
        let grid = editor.roll.grid.get();
        let Some(drag) = editor.roll.drag.clone() else {
            return false;
        };
        if let DrumRollDrag::Velocity(id) = drag {
            let usable = (f32::from(grid.velocity.size.height) - 16.0).max(1.0);
            let fraction =
                (f32::from(grid.velocity.bottom() - position.y) / usable).clamp(0.0, 1.0);
            if let Some(prop) = editor.roll.lane.note_property()
                && let Some(note) = editor
                    .pattern()
                    .notes()
                    .iter()
                    .find(|n| n.id == id && Some(n.instrument) == editor.roll.piece)
            {
                let value = prop.value_at_fraction(fraction);
                if prop.value(note) != value {
                    if editor.roll.lane == RollLane::Velocity {
                        self.apply_pattern_action(PatternAction::NoteVelocity {
                            id,
                            value: value as u8,
                        });
                        return true;
                    }
                    let mut edit = note.clone();
                    if prop.set(&mut edit, value).is_ok() {
                        self.apply_pattern_action(PatternAction::MoveNote(edit));
                    }
                }
            }
            return true;
        }

        let DrumRollDrag::Note {
            origin,
            mut note,
            resize,
            ..
        } = drag
        else {
            unreachable!()
        };
        let delta = position - origin;
        if grid.pixels_per_beat <= 0.0
            || grid.row_height <= 0.0
            || (delta.x.abs() < px(2.0) && (resize || delta.y.abs() < px(2.0)))
        {
            if editor.roll.preview.take().is_some() && self.player.is_some() {
                self.publish_drum_edit();
            }
            return true;
        }
        let beat_delta = f64::from(f32::from(delta.x) / grid.pixels_per_beat);
        let ppq = PPQ as f64;
        let step = editor.roll.snap.ticks().0 as f64 / ppq;
        let end = editor.pattern().length().0 as f64 / ppq;
        let span = TimeSpan {
            start: note.start.0 as f64 / ppq,
            end: (note.start.0 + note.duration.0) as f64 / ppq,
        };
        if resize {
            let span = grid
                .axis()
                .resize_end(span, beat_delta, end, 1.0 / ppq, step);
            note.duration = Tick((span.length() * ppq).round() as i64);
        } else {
            let moved = grid.axis().move_span(span, beat_delta, 0.0, end, step);
            note.start = Tick((moved.start * ppq).round() as i64);
            let pitch =
                i32::from(note.pitch) - (f32::from(delta.y) / grid.row_height).round() as i32;
            note.pitch = pitch.clamp(0, 127) as u8;
        }
        if editor.roll.preview.as_ref() != Some(&note) {
            let previous = editor
                .roll
                .preview
                .as_ref()
                .or_else(|| editor.pattern().notes().iter().find(|n| n.id == note.id));
            let audition = !resize && previous.is_some_and(|n| n.pitch != note.pitch);
            let key = (note.instrument, note.pitch, note.velocity);
            editor.roll.preview = Some(note);
            if audition {
                self.trigger_drum_audition(key.0, key.1, key.2);
            }
            if self.player.is_some() {
                self.publish_drum_edit();
            }
        }
        true
    }

    pub(in crate::ui) fn finish_drum_roll_input(&mut self, position: Point<Pixels>) -> bool {
        if self.pattern_editor.roll.keyboard_key.take().is_some() {
            return true;
        }
        if matches!(
            self.pattern_editor.roll.drag,
            Some(DrumRollDrag::Note { .. })
        ) {
            self.move_drum_roll_input(position);
        }
        let drag = self.pattern_editor.roll.drag.take();
        let active = drag.is_some();
        let preview = self.pattern_editor.roll.preview.take();
        let had_preview = preview.is_some();
        if let (Some(DrumRollDrag::Note { pattern, note, .. }), Some(edit)) = (drag, preview)
            && pattern == self.pattern_editor.session.active
            && self.pattern_editor.pattern().notes().contains(&note)
            && note != edit
        {
            self.apply_pattern_action(PatternAction::MoveNote(edit));
        } else if had_preview {
            self.publish_drum_edit();
        }
        active
    }

    pub(super) fn handle_drum_roll_key(&mut self, key: &str) -> bool {
        let editor = &mut self.pattern_editor;
        if key == "escape" {
            if editor.roll.dragging() {
                let had_preview = editor.roll.preview.is_some();
                editor.roll.clear_drag();
                if had_preview {
                    self.publish_drum_edit();
                }
            } else {
                editor.roll.piece = None;
            }
            return true;
        }
        let Some(mut note) = editor
            .pattern()
            .notes()
            .iter()
            .find(|note| Some(note.id) == editor.roll.selected)
            .cloned()
        else {
            return false;
        };
        let original = note.clone();
        match key {
            "delete" | "backspace" => {
                self.apply_pattern_action(PatternAction::DeleteNote(note.id));
                return true;
            }
            "up" | "k" => note.pitch = note.pitch.saturating_add(1).min(127),
            "down" | "j" => note.pitch = note.pitch.saturating_sub(1),
            "left" | "h" => note.start.0 = (note.start.0 - editor.roll.snap.ticks().0).max(0),
            "right" | "l" => {
                let end = editor.pattern().length().0 - note.duration.0;
                note.start.0 = (note.start.0 + editor.roll.snap.ticks().0).min(end);
            }
            _ => return false,
        }
        if note != original {
            if note.pitch != original.pitch {
                let pitch = note.pitch;
                editor.roll.viewport.reveal_pitch(pitch, &[false; 128]);
                self.trigger_drum_audition(note.instrument, pitch, note.velocity);
            }
            self.apply_pattern_action(PatternAction::MoveNote(note));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::pattern_editor::PatternEditor;
    use elevate::musical::drums::DrumPlaybackSource;

    #[test]
    fn drum_drag_replaces_the_hit_in_playback_only_until_cancelled() {
        let mut editor = PatternEditor::default();
        editor.session.source = DrumPlaybackSource::Pattern;
        let piece = editor.session.kit.add_sample("kick.wav".into()).unwrap();
        editor
            .session
            .active_pattern_mut()
            .notes
            .add_note(piece, Tick(0), Tick(120), 36, 100)
            .unwrap();
        let mut note = editor.pattern().notes()[0].clone();
        editor.roll.drag = Some(DrumRollDrag::Note {
            pattern: editor.session.active,
            origin: Point::default(),
            note: note.clone(),
            resize: false,
        });
        note.start = Tick(PPQ);
        editor.roll.preview = Some(note);
        let preview = editor.playback_session().unwrap();
        let plan = preview.playback_pattern().unwrap().unwrap();
        assert_eq!(plan.notes().len(), 1);
        assert_eq!(plan.notes()[0].start, Tick(PPQ));
        assert_eq!(editor.pattern().notes()[0].start, Tick(0));
        drop(plan);
        drop(preview);
        editor.roll.clear_drag();
        let restored = editor.playback_session().unwrap();
        assert_eq!(
            restored.playback_pattern().unwrap().unwrap().notes()[0].start,
            Tick(0)
        );
    }
}
