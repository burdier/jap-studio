//! Shared controller for the piano roll context menu, toolbar, and keyboard.
use super::{RollAction, RollTool};
use crate::ui::DawApp;
use elevate::musical::{
    clip::MidiClip,
    model::Pattern,
    time::{PPQ, Tick},
};
use gpui::{Context, Window};

/// Length in bars of a newly inserted MIDI clip.
const EMPTY_CLIP_BARS: i64 = 4;

impl DawApp {
    pub(super) fn open_roll_action_form(
        &mut self,
        command: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = elevate::catalog::entries().iter().find(|entry| {
            matches!(entry.action, elevate::catalog::CatalogAction::Invoke(value) if value == command)
        }) else { return; };
        let Some(spec) = entry.action.parameters() else {
            return;
        };
        self.open_action_form(entry, spec, window, cx);
    }

    pub(in crate::ui) fn insert_midi_clip_from_menu(&mut self) {
        let Some(target) = self.clip_menu.take() else {
            return;
        };
        if target.clip_kind.is_some() {
            return;
        }
        self.insert_midi_clip_at(target.track, target.beat);
    }

    pub(in crate::ui) fn insert_midi_clip_at(&mut self, track: usize, beat: f64) {
        if !self.track_accepts_clips(track) {
            self.status_message = "Select a child track to insert MIDI".into();
            return;
        }
        // New clip: 4 bars in the active meter, no notes.
        let pattern = Pattern::new(Tick(EMPTY_CLIP_BARS * self.timeline.meter.ticks_per_bar()))
            .expect("four valid bars");
        let clip = MidiClip::new(
            self.active_instrument_name().to_string(),
            track,
            beat,
            pattern,
        );
        self.timeline.insert_midi_clip(clip);
        self.publish_clip_edit();
        self.open_piano_roll();
        self.status_message = if self.tracks[track].hilo.is_some() {
            "Clip in Thread: Play will distribute each note across branches".into()
        } else if self.tracks[track].parent.is_some_and(|parent| {
            self.tracks
                .iter()
                .any(|group| group.id == parent && group.hilo.is_some())
        }) {
            "Clip on branch: plays only here · clip menu → MIDI Output to choose Thread".into()
        } else {
            "MIDI clip inserted".into()
        };
    }

    pub(in crate::ui) fn sync_timeline_cursor_from_roll(&mut self) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let source_beat = self.piano_roll.cursor.0 as f64 / PPQ as f64;
        let beat = crate::ui::timeline::Timeline::clip_arrangement_beat(
            clip,
            source_beat,
            self.timeline.edit_beat(),
        );
        self.timeline.set_edit_beat(beat);
    }

    pub(in crate::ui) fn sync_roll_cursor_from_timeline(&mut self) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        self.piano_roll.cursor = self.timeline.clip_cursor_tick(clip);
    }

    pub(in crate::ui) fn set_roll_cursor(&mut self, tick: Tick) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let max_tick = (clip.pattern.length().0 - 1).max(0);
        self.piano_roll.cursor = Tick(tick.0.clamp(0, max_tick));
        self.sync_timeline_cursor_from_roll();
    }

    pub(in crate::ui) fn seek_roll_to(
        &mut self,
        position: gpui::Point<gpui::Pixels>,
        clamp_x: bool,
    ) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let grid = self.piano_roll.grid.get();
        let Some(tick) = grid.pick_ruler_tick(position, clip.pattern.length(), clamp_x) else {
            return;
        };
        let max_tick = (clip.pattern.length().0 - 1).max(0);
        let clamped = Tick(tick.0.clamp(0, max_tick));
        let arrangement_beat = crate::ui::timeline::Timeline::clip_arrangement_beat(
            clip,
            clamped.0 as f64 / PPQ as f64,
            self.timeline.edit_beat(),
        );
        self.piano_roll.cursor = clamped;
        if let Err(error) = self.seek_audio(arrangement_beat) {
            self.status_message = error.clone();
            self.piano_roll.hint = error;
        } else {
            // Keep the Piano Roll cursor on the chosen tick even if `seek_audio(0.0)` snapped.
            self.piano_roll.cursor = clamped;
            self.piano_roll.hint =
                format!("Playhead: {}", self.timeline.meter.position_label(clamped));
        }
    }

    pub(in crate::ui) fn ensure_piano_roll(&mut self) {
        if !self.piano_roll.open
            || self.piano_roll.opened_clip.as_ref().map(|c| c.id)
                != self.timeline.midi_clip.as_ref().map(|c| c.id)
        {
            self.open_piano_roll();
        }
    }

    pub(in crate::ui) fn open_piano_roll(&mut self) {
        self.end_roll_drag();
        self.release_chord_audition();
        let Some(clip) = &self.timeline.midi_clip else {
            return;
        };
        self.fx.editor_track = None;
        self.timeline.sample_editor.silence();
        self.timeline.sample_editor.id = None;
        self.timeline.sample_editor.draft = None;
        self.cursor_row = clip.track;
        let cursor = self.timeline.clip_cursor_tick(clip);
        // Only reset state tied to the clip's identity; preserve preferences.
        if let Some(clip_arp) = &clip.arp {
            self.piano_roll.arp = clip_arp.clone();
        }
        if let Some((root, minor)) = clip.pattern.import_timing().scale() {
            self.piano_roll.scale_root = root;
            self.piano_roll.scale_minor = minor;
        }
        self.piano_roll.opened_clip = Some(clip.clone());
        self.piano_roll.open = true;
        self.piano_roll.cursor = cursor;
        self.piano_roll.selected = None;
        self.piano_roll.selected_notes.clear();
        self.piano_roll.hovered_note = None;
        self.piano_roll.hovered_resize_edge = false;
        self.piano_roll.selected_control = None;
        self.piano_roll.lane_menu = None;
        self.piano_roll.lane_preset_menu = None;
        self.piano_roll.choices = None;
        let bar_beats = f64::from(self.timeline.meter.ticks_per_bar() as f32 / PPQ as f32);
        self.piano_roll.viewport = super::navigation::RollViewport::for_clip(
            clip.pattern_beats(),
            bar_beats,
            clip.pattern.notes(),
        );
        self.timeline.end_clip_drag();
    }

    pub(in crate::ui) fn apply_roll_action(
        &mut self,
        action: RollAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            RollAction::ChooseLane => {
                self.piano_roll.choices = None;
                self.piano_roll.lane_menu = Some(super::RollLaneMenu {
                    position: gpui::point(gpui::px(10.0), gpui::px(320.0)),
                    selected: super::lane::LANE_MENU_ITEMS
                        .iter()
                        .position(|item| item.lane == self.piano_roll.active_lane)
                        .unwrap_or(0),
                });
            }
            RollAction::SetLaneScope(scope) => self.piano_roll.lane_scope = scope,
            RollAction::ApplyLanePreset(preset) => {
                self.piano_roll.lane_preset_menu = None;
                self.apply_lane_preset(preset);
            }
            RollAction::TrackSolo => {
                if let Some(clip) = &self.timeline.midi_clip {
                    self.toggle_track_solo(clip.track);
                }
            }
            RollAction::Form(command) => self.open_roll_action_form(command, window, cx),
            RollAction::ZoomWidth(factor) => {
                if let Some(clip) = &self.timeline.midi_clip {
                    let grid = self.piano_roll.grid.get();
                    self.piano_roll.viewport.zoom_at(
                        grid,
                        grid.notes.center(),
                        clip.pattern_beats(),
                        factor,
                    );
                }
            }
            RollAction::ZoomHeight(factor) => {
                let grid = self.piano_roll.grid.get();
                self.piano_roll
                    .viewport
                    .zoom_vertical_at(grid, grid.notes.center(), factor);
            }
            RollAction::ResetView => {
                if let Some(clip) = &self.timeline.midi_clip {
                    let bar_beats =
                        f64::from(self.timeline.meter.ticks_per_bar() as f32 / PPQ as f32);
                    self.piano_roll.viewport = super::navigation::RollViewport::for_clip(
                        clip.pattern_beats(),
                        bar_beats,
                        clip.pattern.notes(),
                    );
                } else {
                    self.piano_roll.viewport = Default::default();
                }
            }
            RollAction::Close if self.piano_roll_window.is_some() => {
                self.toggle_piano_roll_window(cx)
            }
            RollAction::Close => {
                self.end_roll_drag();
                self.release_chord_audition();
                self.piano_roll.open = false;
                self.sync_bottom_tab_after_close();
                self.workspace_focus.active = crate::ui::workspace_focus::Panel::Arrangement;
                window.focus(&self.focus_handle, cx);
            }
            RollAction::ToggleWindow => self.toggle_piano_roll_window(cx),
            RollAction::PreviousClip => self.step_roll_clip(-1),
            RollAction::NextClip => self.step_roll_clip(1),
            RollAction::Tool(tool) => {
                self.end_roll_drag();
                let tool = if tool == RollTool::Pitch && self.piano_roll.tool == tool {
                    RollTool::Select
                } else {
                    tool
                };
                self.piano_roll.tool = tool;
                self.piano_roll.hint = match tool {
                    RollTool::Select => "Pointer: click selects · drag to move · double-click creates / deletes · Delete removes selection",
                    RollTool::Box => "Drag a region to select · Delete: remove · Esc: cancel",
                    RollTool::EraseRegion => "Drag a region; notes inside are deleted on release · Esc: cancel",
                    RollTool::Pitch => "Drag on the curve · Shift: cents · double-click: remove point · Alt+click: reset note",
                    _ => "MIDI tool active",
                }.into();
            }
            RollAction::Quantize => self.open_roll_action_form("midi.quantize", window, cx),
            RollAction::Humanize => {
                self.execute_script_command("midi.humanize", cx);
            }
            RollAction::Gate => self.open_roll_action_form("midi.gate", window, cx),
            RollAction::Swing => self.open_roll_action_form("midi.swing", window, cx),
            RollAction::ClampScale => {
                self.execute_script_command("midi.scale.clamp", cx);
            }
            RollAction::ScaleLock => {
                self.piano_roll.scale_lock = !self.piano_roll.scale_lock;
                self.piano_roll.hint = if self.piano_roll.scale_lock {
                    "Scale lock ON · drawn/moved notes snap to active scale".into()
                } else {
                    "Scale lock OFF".into()
                };
            }
            RollAction::Legato => self.apply_roll_legato(),
            RollAction::Velocity => self.open_roll_action_form("midi.velocity", window, cx),
            RollAction::Random => self.open_roll_action_form("midi.random", window, cx),
            RollAction::ChooseDrawLength => self.choose_roll_value("length"),
            RollAction::ChooseRoot => self.choose_roll_value("root"),
            RollAction::ChooseScale => self.choose_roll_value("scale"),
            RollAction::ToggleScaleKeyboard => {
                self.piano_roll.show_scale_keyboard = !self.piano_roll.show_scale_keyboard
            }
            RollAction::NoteNames => {
                self.piano_roll.show_note_names = !self.piano_roll.show_note_names
            }
            RollAction::ToggleClipLoop => {
                self.toggle_roll_clip_property(true);
            }
            RollAction::ToggleClipMute => {
                self.toggle_roll_clip_property(false);
            }
            RollAction::ChooseClipColor => self.choose_roll_value("color"),
            RollAction::ChooseClip => self.choose_roll_value("clip"),
            RollAction::OpenSettings => self.open_settings(),
            RollAction::InspectorTab(tab) => self.roll_inspector(tab),
            RollAction::ToggleEdits => self.piano_roll.edit_tools = !self.piano_roll.edit_tools,
            RollAction::ToggleToy => self.toggle_toy(cx),
            RollAction::ToggleFlujoPanel => {
                self.roll_inspector(if self.piano_roll.inspector_tab == 7 {
                    0
                } else {
                    7
                })
            }
            RollAction::GrooveAudio => self.pick_groove_audio(cx),
            RollAction::Groove(edit) => {
                if let Err(error) = self.edit_groove(edit) {
                    self.piano_roll.hint = error;
                }
            }
            RollAction::Flujo(edit) => {
                if let Err(e) = self.edit_flujo(edit) {
                    self.piano_roll.hint = e;
                }
            }
            RollAction::ChordDegree(deg) => {
                self.piano_roll.chord_pad.select_degree(deg);
                let name = super::chord::ChordPadState::degree_chord_name(
                    self.piano_roll.scale_root,
                    self.piano_roll.scale_minor,
                    self.piano_roll.chord_pad.degree,
                    self.piano_roll.chord_pad.color,
                );
                self.piano_roll.hint = format!(
                    "Hay Chord · Selected degree: {name} (double-click or '+ Insert' to stamp)"
                );
            }
            RollAction::ChordColor(color) => {
                self.piano_roll.chord_pad.set_color(color);
            }
            RollAction::ChordColorAll => {
                self.piano_roll.chord_pad.apply_color_to_all();
                self.piano_roll.hint = "Hay Chord · Color applied to all 7 chords".into();
            }
            RollAction::ChordVoicing(voicing) => {
                self.piano_roll.chord_pad.set_voicing(voicing);
            }
            RollAction::ChordToggleBass => {
                self.piano_roll.chord_pad.toggle_bass();
            }
            RollAction::ChordToggleMidiMode => {
                let next = !self.piano_roll.chord_pad.midi_chord_mode;
                if !next {
                    self.release_midi_chord_expander();
                }
                self.piano_roll.chord_pad.midi_chord_mode = next;
                self.piano_roll.hint = if next {
                    "🎹 MIDI keyboard chords ACTIVE · play any key to audition chords in scale"
                        .into()
                } else {
                    "MIDI keyboard restored to single notes".into()
                };
                self.status_message = self.piano_roll.hint.clone();
            }
            RollAction::ChordInversion(inv) => {
                self.piano_roll.chord_pad.set_inversion(inv);
            }
            RollAction::ChordStrum(strum) => {
                self.piano_roll.chord_pad.strum_ticks = strum.clamp(0, 120);
            }
            RollAction::ChordInsertAtCursor => {
                self.insert_chord_at_cursor(cx);
            }
            RollAction::ChordApplySelection => {
                self.apply_chord_to_selection(cx);
            }
            RollAction::ChordRecoverMidi => {
                self.recover_chord_midi_into_roll(cx);
            }
            RollAction::ChordSequenceUnit(unit) => {
                self.piano_roll.chord_sequence.unit = unit;
            }
            RollAction::ChordSequenceSlot(index) => {
                let sequence = &mut self.piano_roll.chord_sequence;
                if let Some(slot) = sequence.slots.get_mut(index) {
                    sequence.selected = index;
                    if slot.is_none() {
                        *slot = Some(self.piano_roll.chord_pad);
                    }
                }
            }
            RollAction::ChordSequenceReplace(index) => {
                self.release_chord_audition();
                if let Some(slot) = self.piano_roll.chord_sequence.slots.get_mut(index) {
                    *slot = Some(self.piano_roll.chord_pad);
                    self.piano_roll.chord_sequence.selected = index;
                }
            }
            RollAction::ChordSequenceClear(index) => {
                self.release_chord_audition();
                if let Some(slot) = self.piano_roll.chord_sequence.slots.get_mut(index) {
                    *slot = None;
                }
            }
            RollAction::ChordSequenceInvert(index, delta) => {
                self.release_chord_audition();
                if let Some(Some(slot)) = self.piano_roll.chord_sequence.slots.get_mut(index) {
                    slot.inversion = (slot.inversion + delta).clamp(-2, 3);
                    self.piano_roll.chord_sequence.selected = index;
                }
            }
            RollAction::ChordSequenceResize(delta) => {
                let sequence = &mut self.piano_roll.chord_sequence;
                if delta > 0 && sequence.slots.len() < 16 {
                    sequence.slots.push(None);
                } else if delta < 0 && sequence.slots.len() > 1 {
                    if sequence.slots.last().is_some_and(Option::is_some) {
                        self.status_message = "Clear the last slot before removing it".into();
                    } else {
                        sequence.slots.pop();
                        sequence.selected = sequence.selected.min(sequence.slots.len() - 1);
                    }
                }
            }
            RollAction::ChordSequenceInsert => self.insert_chord_sequence(cx),
            RollAction::MpePreset(preset) => self.apply_mpe_preset(preset),
            RollAction::MpeSetSlide(value) => self.apply_mpe_note_property(
                elevate::musical::note_expression::NoteProperty::Slide,
                i16::from(value),
            ),
            RollAction::MpeSetPressure(value) => self.apply_mpe_note_property(
                elevate::musical::note_expression::NoteProperty::Pressure,
                i16::from(value),
            ),
            RollAction::MpeOpenLane(lane) => {
                self.piano_roll.velocities = true;
                self.piano_roll.active_lane = lane;
                self.piano_roll.selected_control = None;
                self.piano_roll.control_drag = false;
                self.piano_roll.lane_span = None;
                self.piano_roll.lane_menu = None;
                self.piano_roll.hint = format!("MPE · {} · {}", lane.label(), lane.description());
            }
            RollAction::Subdivide => {
                self.execute_script_command("midi.subdivide", cx);
            }
            RollAction::GridFiner => self.change_roll_grid(true),
            RollAction::GridCoarser => self.change_roll_grid(false),
            RollAction::HumanizeAmount(amount) => {
                self.piano_roll.humanize_amount = amount;
                self.piano_roll.hint = format!("Humanize: {amount}%");
            }
            RollAction::Copy => self.roll_copy(false),
            RollAction::Cut => self.roll_copy(true),
            RollAction::Paste => self.roll_paste(),
            RollAction::SelectAll => self.select_all_roll_notes(),
            RollAction::ClearSelection => self.clear_roll_selection(),
            RollAction::DeleteSelection => self.delete_roll_selection(),
            RollAction::GhostNotes => self.piano_roll.ghost_notes = !self.piano_roll.ghost_notes,
            RollAction::Follow => self.piano_roll.follow = !self.piano_roll.follow,
            RollAction::Velocities => self.piano_roll.velocities = !self.piano_roll.velocities,
            RollAction::SetLane(lane) => {
                self.piano_roll.active_lane = lane;
                self.piano_roll.selected_control = None;
                self.piano_roll.control_drag = false;
                self.piano_roll.lane_span = None;
                self.piano_roll.lane_menu = None;
                self.piano_roll.hint =
                    format!("Active lane: {} · {}", lane.label(), lane.description());
            }
            RollAction::CycleLaneContour => {
                self.piano_roll.lane_contour = self.piano_roll.lane_contour.next();
                self.piano_roll.hint = format!(
                    "Lane contour: {} · drag across notes (or Alt+drag) to shape",
                    self.piano_roll.lane_contour.label()
                );
            }
            RollAction::SetLaneContour(shape) => {
                self.piano_roll.lane_contour = shape;
                self.piano_roll.hint = format!(
                    "Lane contour: {} · drag across notes (or Alt+drag) to shape",
                    shape.label()
                );
            }
            RollAction::HighlightScale => {
                self.piano_roll.highlight_scale = !self.piano_roll.highlight_scale
            }
        }
    }

    fn apply_roll_legato(&mut self) {
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        if clip.props.locked {
            self.piano_roll.hint = "Clip locked".into();
            return;
        }
        let Some(pattern) = legato_pattern(&clip.pattern, &self.piano_roll.selected_notes) else {
            self.piano_roll.hint = "Notes already legato".into();
            return;
        };
        let ids = [clip.id];
        let before = self.timeline.midi_edit_draft(&ids);
        if let Some(clip) = self.timeline.midi_clip.as_mut() {
            clip.replace_pattern(pattern);
        }
        self.timeline.commit_midi_edit(before, &ids);
        self.publish_clip_edit();
        self.commit_history_now("Legato notes");
        self.piano_roll.hint = "Legato applied".into();
    }
}

/// Extends each targeted note's duration up to the next distinct note start (or pattern end).
pub(in crate::ui) fn legato_pattern(
    pattern: &Pattern,
    selected: &[elevate::musical::model::NoteId],
) -> Option<Pattern> {
    let notes = pattern.notes();
    if notes.is_empty() {
        return None;
    }
    let select_all = selected.is_empty();
    if !select_all && !notes.iter().any(|note| selected.contains(&note.id)) {
        return None;
    }
    let mut starts: Vec<i64> = notes.iter().map(|note| note.start.0).collect();
    starts.sort_unstable();
    starts.dedup();
    let end_limit = pattern.length().0;
    let mut changed = false;
    let updated: Vec<_> = notes
        .iter()
        .cloned()
        .map(|mut note| {
            if select_all || selected.contains(&note.id) {
                let next_idx = starts.partition_point(|&start| start <= note.start.0);
                let target_end = starts
                    .get(next_idx)
                    .copied()
                    .unwrap_or(end_limit)
                    .min(end_limit);
                let next_duration = (target_end - note.start.0).max(1);
                if note.duration.0 != next_duration {
                    note.duration = Tick(next_duration);
                    changed = true;
                }
            }
            note
        })
        .collect();
    if !changed {
        return None;
    }
    pattern.with_notes(updated, pattern.next_id()).ok()
}

#[cfg(test)]
mod tests {
    use super::legato_pattern;
    use elevate::musical::{
        model::{InstrumentId, Pattern},
        time::{PPQ, Tick},
    };

    #[test]
    fn legato_extends_notes_and_chords_to_next_start_or_clip_end() {
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let inst = InstrumentId(1);
        let c3 = pattern
            .add_note(inst, Tick(0), Tick(PPQ / 4), 48, 100)
            .unwrap();
        let e3 = pattern
            .add_note(inst, Tick(0), Tick(PPQ / 2), 52, 100)
            .unwrap();
        let d3 = pattern
            .add_note(inst, Tick(2 * PPQ), Tick(PPQ / 2), 50, 100)
            .unwrap();

        let next = legato_pattern(&pattern, &[]).expect("all notes extend");
        assert_eq!(
            next.notes().iter().find(|n| n.id == c3).unwrap().duration,
            Tick(2 * PPQ)
        );
        assert_eq!(
            next.notes().iter().find(|n| n.id == e3).unwrap().duration,
            Tick(2 * PPQ)
        );
        assert_eq!(
            next.notes().iter().find(|n| n.id == d3).unwrap().duration,
            Tick(2 * PPQ)
        );

        // Selected subset only mutates the selected note.
        let single = legato_pattern(&pattern, &[c3]).expect("single selected");
        assert_eq!(
            single.notes().iter().find(|n| n.id == c3).unwrap().duration,
            Tick(2 * PPQ)
        );
        assert_eq!(
            single.notes().iter().find(|n| n.id == e3).unwrap().duration,
            Tick(PPQ / 2)
        );
    }
}
