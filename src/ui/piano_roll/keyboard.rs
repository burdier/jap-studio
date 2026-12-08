//! Keyboard navigation for piano roll actions and menus.
use super::{RollAction, RollTool};
use crate::ui::DawApp;
use gpui::{Context, KeyDownEvent, Window};

impl DawApp {
    pub(in crate::ui) fn handle_roll_selection_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.command_open
            || self.piano_roll.choices.is_some()
            || self.piano_roll.lane_menu.is_some()
        {
            return false;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.alt || !(modifiers.control || modifiers.platform) {
            return false;
        }
        let key = event.keystroke.key.to_ascii_lowercase();
        match key.as_str() {
            "d" if !modifiers.shift => {
                if !event.is_held {
                    self.duplicate_roll_notes();
                }
                return true;
            }
            "z" | "y" => {
                if !event.is_held && self.piano_roll.drag.is_none() {
                    if key == "y" || modifiers.shift {
                        self.redo_project();
                    } else {
                        self.undo_project();
                    }
                }
                return true;
            }
            _ => {}
        }
        let action = match event.keystroke.key.to_lowercase().as_str() {
            "a" if modifiers.shift => RollAction::ClearSelection,
            "a" => RollAction::SelectAll,
            "c" if !modifiers.shift => RollAction::Copy,
            "x" if !modifiers.shift => RollAction::Cut,
            "v" if !modifiers.shift => RollAction::Paste,
            _ => return false,
        };
        self.apply_roll_action(action, window, cx);
        true
    }

    pub(in crate::ui) fn handle_roll_nudge_key(&mut self, event: &KeyDownEvent) -> bool {
        if self.command_open
            || self.piano_roll.choices.is_some()
            || self.piano_roll.lane_menu.is_some()
            || self.piano_roll.drag.is_some()
        {
            return false;
        }
        let m = event.keystroke.modifiers;
        if m.control || m.platform {
            return false;
        }
        let key = event.keystroke.key.as_str();
        if self.piano_roll.selected_notes.is_empty() {
            return false;
        }
        match key {
            "up" | "down" if !m.alt => {
                let delta: i32 = match (key == "up", m.shift) {
                    (true, true) => 12,
                    (false, true) => -12,
                    (true, false) => 1,
                    (false, false) => -1,
                };
                self.transpose_roll_selection(delta);
                true
            }
            "left" | "right" if m.alt && !m.shift => {
                let step = self.piano_roll.resolution.ticks().0;
                let delta = if key == "right" { step } else { -step };
                self.nudge_roll_selection(delta);
                true
            }
            _ => false,
        }
    }

    fn transpose_roll_selection(&mut self, delta: i32) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let selected: std::collections::HashSet<_> =
            self.piano_roll.selected_notes.iter().copied().collect();
        if selected.is_empty() {
            return;
        }
        let mut updates = Vec::new();
        let mut audition = None;
        let scale = self
            .piano_roll
            .scale_lock
            .then(|| self.piano_roll.pitch_scale());
        for note in clip.notes().iter().filter(|n| selected.contains(&n.id)) {
            let next_pitch = match scale {
                Some(active_scale) => active_scale.step_in_scale(note.pitch, delta),
                None => (i32::from(note.pitch) + delta).clamp(0, 127) as u8,
            };
            if next_pitch != note.pitch {
                updates.push((note.id, next_pitch));
                audition = Some(next_pitch);
            }
        }
        if updates.is_empty() {
            return;
        }
        let Ok(pattern) = clip.pattern.with_note_pitches(&updates) else {
            return;
        };
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(pattern);
        }
        self.timeline.commit_midi_edit(before, &ids);
        self.publish_clip_edit();
        self.commit_history_now("Transpose notes");
        if self.player.is_none()
            && let Some(pitch) = audition
        {
            self.audition_roll_pitch(pitch);
            self.stop_roll_audition();
        }
        self.piano_roll.hint = if delta.abs() == 12 {
            format!("Transposed {:+} octave", delta / 12)
        } else {
            format!("Transposed {:+} st", delta)
        };
    }

    fn nudge_roll_selection(&mut self, delta_ticks: i64) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let selected: std::collections::HashSet<_> =
            self.piano_roll.selected_notes.iter().copied().collect();
        if selected.is_empty() {
            return;
        }
        let clip_len = clip.pattern.length().0;
        let min_start = clip
            .notes()
            .iter()
            .filter(|n| selected.contains(&n.id))
            .map(|n| n.start.0)
            .min()
            .unwrap_or(0);
        let max_end = clip
            .notes()
            .iter()
            .filter(|n| selected.contains(&n.id))
            .map(|n| n.start.0 + n.duration.0)
            .max()
            .unwrap_or(0);
        let clamped_delta = delta_ticks.clamp(-min_start, (clip_len - max_end).max(0));
        if clamped_delta == 0 {
            return;
        }
        let moved_notes: Vec<_> = clip
            .notes()
            .iter()
            .cloned()
            .map(|mut note| {
                if selected.contains(&note.id) {
                    note.start = elevate::musical::time::Tick(note.start.0 + clamped_delta);
                }
                note
            })
            .collect();
        let Ok(pattern) = clip.pattern.with_notes(moved_notes, clip.pattern.next_id()) else {
            return;
        };
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(pattern);
        }
        self.timeline.commit_midi_edit(before, &ids);
        self.publish_clip_edit();
        self.commit_history_now("Nudge notes");
        self.piano_roll.hint = format!(
            "Nudged {:+} step (1/{})",
            clamped_delta.signum(),
            self.piano_roll.resolution.denominator()
        );
    }

    pub(in crate::ui) fn handle_roll_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(menu) = &mut self.piano_roll.choices {
            let total = menu.rows.len();
            match key {
                "escape" => self.piano_roll.choices = None,
                "up" if total > 0 => menu.selected = (menu.selected + total - 1) % total,
                "down" if total > 0 => menu.selected = (menu.selected + 1) % total,
                "enter" | "space" if total > 0 => {
                    let command = menu.rows[menu.selected].1.clone();
                    self.piano_roll.choices = None;
                    self.execute_command_with_context(&command, window, cx);
                }
                _ => {}
            }
            return;
        }
        if let Some(menu) = &mut self.piano_roll.lane_menu {
            let total = super::lane::LANE_MENU_ITEMS.len();
            match key {
                "escape" => {
                    self.piano_roll.lane_menu = None;
                    return;
                }
                "up" => {
                    menu.selected = (menu.selected + total - 1) % total;
                    return;
                }
                "down" => {
                    menu.selected = (menu.selected + 1) % total;
                    return;
                }
                "enter" | "space" => {
                    let selected_lane = super::lane::LANE_MENU_ITEMS
                        .get(menu.selected)
                        .map(|item| item.lane)
                        .unwrap_or(super::RollLane::Velocity);
                    self.apply_roll_action(RollAction::SetLane(selected_lane), window, cx);
                    return;
                }
                _ => {}
            }
        }
        let action = match key {
            "0" => Some(RollAction::ResetView),
            "escape" if self.piano_roll.drag.is_some() || self.piano_roll.pitch_drag.is_some() => {
                Some(RollAction::ClearSelection)
            }
            "escape" => Some(RollAction::Close),
            "delete" | "backspace" => Some(RollAction::DeleteSelection),
            "v" => Some(RollAction::Tool(RollTool::Select)),
            "b" => Some(RollAction::Tool(RollTool::Draw)),
            "e" | "E" => Some(RollAction::Tool(RollTool::Erase)),
            "p" => Some(RollAction::Tool(RollTool::Paint)),
            "m" => Some(RollAction::Tool(RollTool::Mute)),
            "q" => Some(RollAction::Quantize),
            "H" => Some(RollAction::Humanize),
            "left" | "right" => {
                let direction = if key == "left" { -1 } else { 1 };
                let next =
                    self.piano_roll.cursor.0 + direction * self.piano_roll.resolution.ticks().0;
                self.set_roll_cursor(elevate::musical::time::Tick(next));
                None
            }
            "down" | "up" => {
                if let Some(clip) = &self.timeline.midi_clip {
                    let notes = clip.notes();
                    if !notes.is_empty() {
                        let current = notes
                            .iter()
                            .position(|n| Some(n.id) == self.piano_roll.selected);
                        let next = match (current, key == "down") {
                            (Some(i), true) => (i + 1) % notes.len(),
                            (Some(i), false) => (i + notes.len() - 1) % notes.len(),
                            (None, _) => 0,
                        };
                        self.piano_roll.selected = Some(notes[next].id);
                        self.piano_roll.selected_notes = vec![notes[next].id];
                    }
                }
                None
            }
            _ => None,
        };
        if let Some(action) = action {
            self.apply_roll_action(action, window, cx);
        }
    }
}
