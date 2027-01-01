use super::{Page, Staff};
use crate::ui::{
    DawApp,
    piano_roll::{RollDrag, geometry::Grid},
};
use elevate::musical::{
    model::NoteId,
    notation::{midi_pitch, staff_step},
    time::{PPQ, Tick},
};
use gpui::{Bounds, MouseDownEvent, Pixels, Point, point, px, size};

pub(in crate::ui::piano_roll) struct StaffDrag {
    origin: Point<Pixels>,
    pitch: u8,
    flat: bool,
}

impl Page {
    pub(in crate::ui) fn baseline(&self, pitch: u8, bass: bool, split: Option<u8>) -> (f32, i32) {
        if let (Some(lower), Some(split)) = (self.lower, split)
            && pitch < split
        {
            return (lower, staff_step(43, false));
        }
        (
            self.bottom,
            staff_step(
                if bass && self.lower.is_none() {
                    43
                } else if self.guitar {
                    52
                } else {
                    64
                },
                false,
            ),
        )
    }

    fn staff_at(&self, y: f32, bass: bool) -> (f32, i32) {
        if let Some(lower) = self.lower
            && y > (self.bottom + lower) / 2. - 2.
        {
            return (lower, staff_step(43, false));
        }
        self.baseline(127, bass, None)
    }

    fn hit(&self, x: f32, y: f32) -> Option<NoteId> {
        self.heads
            .iter()
            .filter_map(|h| {
                let d = ((h.x - x) / 0.78).powi(2) + ((h.y - y) / 0.46).powi(2);
                (d <= 1.).then_some((h.id, d))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|hit| hit.0)
    }

    pub(in crate::ui) fn has_ruler(bounds: Bounds<Pixels>) -> bool {
        f32::from(bounds.size.height) >= 132.
    }

    pub(in crate::ui) fn layout(&self, bounds: Bounds<Pixels>) -> (Bounds<Pixels>, f32) {
        // Keep the middle staff line still when an accent or dynamic changes the SVG's crop.
        let middle = (self.bottom + self.lower.unwrap_or(self.bottom)) / 2. - 2.;
        let radius = middle.max(self.height - middle);
        let h = f32::from(bounds.size.height);
        let ruler = if Self::has_ruler(bounds) { 22. } else { 0. };
        let scale = ((f32::from(bounds.size.width) - 32.) / self.width)
            .min((h - ruler - 8.) / (2. * radius + 0.8))
            .clamp(0.1, 16.);
        let extent = size(px(self.width * scale), px(self.height * scale));
        (
            Bounds::new(
                point(
                    bounds.center().x - extent.width / 2.,
                    bounds.center().y + px(ruler / 2. - middle * scale),
                ),
                extent,
            ),
            scale,
        )
    }
}

impl Staff {
    fn position(&self, pos: Point<Pixels>) -> Option<(f32, f32)> {
        let page = self.page.as_ref()?;
        let (rect, scale) = page.layout(self.bounds.get());
        let delta = pos - rect.origin;
        Some((f32::from(delta.x) / scale, f32::from(delta.y) / scale))
    }
    pub(in crate::ui) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

impl super::PianoRoll {
    fn score_step(&self) -> i64 {
        if let Some(p) = self.score.reading.performance {
            return p.unit();
        }
        if self.score.reading.piano.is_some_and(|p| p.simplify) {
            return PPQ / 2;
        }
        let figure = self.draw_length.ticks().0;
        let unit = if self.score.dotted {
            figure / 2
        } else {
            figure
        };
        self.resolution.ticks().0.min(unit).min(PPQ / 4)
    }

    pub(in crate::ui::piano_roll) fn drag_step(&self) -> i64 {
        if self.score.dragging()
            && (self.score.reading.performance.is_some()
                || self.score.reading.piano.is_some_and(|p| p.simplify))
        {
            // The pointer has already snapped to the written pulse.
            1
        } else if self.score.dragging() {
            self.score_step()
        } else {
            self.resolution.ticks().0
        }
    }

    pub(in crate::ui::piano_roll) fn drag_grid(&self) -> Grid {
        if self.score.dragging() {
            Grid {
                row_height: 10.,
                pixels_per_beat: 256.,
                ..Grid::default()
            }
        } else {
            self.grid.get()
        }
    }

    pub(in crate::ui::piano_roll) fn drag_position(&self, pos: Point<Pixels>) -> Point<Pixels> {
        let staff = &self.score;
        let Some(drag) = &staff.drag else { return pos };
        let Some(page) = &staff.page else {
            return Point::default();
        };
        let Some((x, y)) = staff.position(pos) else {
            return Point::default();
        };
        let Some((start, base)) = staff.position(drag.origin) else {
            return Point::default();
        };
        let step = staff_step(drag.pitch, drag.flat);
        let (origin_line, origin_step) = page.staff_at(base, staff.reading.bass);
        let (target_line, target_step) = page.staff_at(y, staff.reading.bass);
        let rows = target_step - origin_step
            + ((target_line - y - origin_line + base) * 2.).round() as i32;
        let accidental = i32::from(drag.pitch) - i32::from(midi_pitch(step, 0));
        let pitch = midi_pitch(step + rows, accidental);
        let grid = self.drag_grid();
        let mut delta = page.tick(x) - page.tick(start);
        if let Some(pulse) = staff.reading.performance.map(|p| p.pulse()).or_else(|| {
            staff
                .reading
                .piano
                .filter(|p| p.simplify)
                .map(|p| p.pulse())
        }) {
            let unit = self.score_step() as f32;
            delta = (delta / unit).round() * unit * pulse as f32 / PPQ as f32;
        }
        point(
            px(delta / PPQ as f32 * grid.pixels_per_beat),
            px((f32::from(drag.pitch) - f32::from(pitch)) * grid.row_height),
        )
    }
}

impl DawApp {
    pub(in crate::ui) fn score_hover(&mut self, pos: Point<Pixels>) {
        let step = self.piano_roll.score_step();
        let scale = self
            .piano_roll
            .scale_lock
            .then(|| self.piano_roll.pitch_scale());
        let staff = &mut self.piano_roll.score;
        staff.hover = None;
        staff.hovered = None;
        let bounds = staff.bounds.get();
        if Page::has_ruler(bounds) && pos.y < bounds.top() + px(22.) {
            return;
        }
        let Some((x, y)) = staff.position(pos) else {
            return;
        };
        let Some(page) = &staff.page else { return };
        let (line, base) = page.staff_at(y, staff.reading.bass);
        staff.hovered = page.hit(x, y);
        if staff.hovered.is_some()
            || x < page.x(0.) - 0.75
            || x > page.width
            || (y - line + 2.).abs() > 8.
        {
            return;
        }
        let length = staff.meter(self.timeline.meter).ticks_per_bar();
        let tick =
            ((page.tick(x) / step as f32).round() as i64 * step).min((page.span - 1) / step * step);
        let pitch = midi_pitch(base + ((line - y) * 2.).round() as i32, staff.accidental);
        let pitch = scale.map_or(pitch, |s| s.snap(pitch));
        let at = staff.bar * length + tick;
        if self
            .timeline
            .midi_clip
            .as_ref()
            .is_some_and(|clip| staff.source(at) < clip.pattern.length().0)
        {
            staff.hover = Some((at, pitch));
        }
    }

    pub(in crate::ui) fn score_down(&mut self, event: &MouseDownEvent, erase: bool) {
        self.end_roll_drag();
        self.score_hover(event.position);
        let staff = &self.piano_roll.score;
        let hit = staff.hovered;
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let Some(id) = hit else {
            if staff.multi {
                return;
            }
            if !erase && let Some((tick, pitch)) = staff.hover {
                let flat = staff.accidental < 0;
                let tick = staff.source(tick);
                let duration = staff.source(self.piano_roll.score_duration());
                self.piano_roll.cursor = Tick(tick);
                self.piano_roll.score.hover = None;
                self.insert_roll_note_at(Tick(tick), pitch, Tick(duration), flat);
            }
            return;
        };
        if erase {
            self.delete_roll_notes(&[id]);
            return;
        }
        let Some(n) = clip.notes().iter().find(|note| note.id == id) else {
            return;
        };
        let roll = &mut self.piano_roll;
        if roll.score.multi || event.modifiers.control || event.modifiers.platform {
            if roll.selected_notes.contains(&id) {
                roll.selected_notes.retain(|other| *other != id);
            } else {
                roll.selected_notes.push(id);
            }
            roll.selected = roll.selected_notes.last().copied();
            return;
        }
        if !roll.selected_notes.contains(&id) {
            roll.selected_notes = vec![id];
        }
        roll.selected = Some(id);
        roll.cursor = n.start;
        // Clicking a continuation must not send the editor back to the attack page.
        let bar = roll.score.meter(self.timeline.meter).ticks_per_bar();
        roll.score.selection = Some((n.id, roll.score.reading.attack(n.start.0) / bar));
        roll.score.drag = Some(StaffDrag {
            origin: event.position,
            pitch: n.pitch,
            flat: n.expression.prefer_flat || roll.score.flats(),
        });
        roll.drag = Some(RollDrag::Move {
            origin: Point::default(),
            current: Point::default(),
            original: clip.pattern.clone(),
            notes: roll.selected_notes.clone(),
            duplicate: event.modifiers.alt,
        });
        if self.player.is_none() {
            self.audition_roll_note(n.pitch, clip.audition_velocity(n));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::grid::NoteGrid;

    #[test]
    fn staff_allows_adjacent_short_figures_without_changing_midi_grid() {
        let mut roll = super::super::PianoRoll::default();
        roll.draw_length = NoteGrid::new(64).unwrap();
        assert_eq!(roll.score_step(), PPQ / 16);
        roll.score.dotted = true;
        assert_eq!(roll.score_duration(), 3 * roll.score_step());
        assert_eq!(roll.drag_step(), PPQ / 4);
    }
}
