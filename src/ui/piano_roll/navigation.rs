//! Musical piano roll viewport: horizontal scale and time/pitch offset.
use super::geometry::{FIRST_PITCH, Grid, LAST_PITCH};
use crate::ui::{
    CenterView, DawApp,
    navigation::{Navigation, pinch_factor, scroll_navigation},
    workspace_focus::Panel,
};
use elevate::musical::{clip::MidiClip, drums::DrumPlaybackSource, time::PPQ};
use gpui::{Context, PinchEvent, Pixels, Point, ScrollEvent, px};

#[derive(Clone, Copy)]
pub(in crate::ui) struct RollViewport {
    pub zoom: f64,
    pub vertical_zoom: f32,
    pub first_beat: f64,
    pub top_pitch: f32,
}

impl Default for RollViewport {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            vertical_zoom: 1.0,
            first_beat: 0.0,
            top_pitch: f32::from(LAST_PITCH),
        }
    }
}

impl RollViewport {
    /// Comfortable default framing: shows ~4 bars (4 chords) wide and ~1.8 octaves
    /// centered on the clip's register to avoid having to zoom upon opening.
    pub fn for_clip(
        clip_beats: f64,
        bar_beats: f64,
        notes: &[elevate::musical::model::NoteEvent],
    ) -> Self {
        let target_beats = (bar_beats.max(1.0) * 4.0).max(4.0);
        let zoom = if clip_beats.is_finite() && clip_beats > target_beats {
            (clip_beats / target_beats).clamp(1.0, 64.0)
        } else {
            1.0
        };
        let total_rows = f32::from(LAST_PITCH - FIRST_PITCH + 1);
        let (vertical_zoom, top_pitch) = if let (Some(min_p), Some(max_p)) = (
            notes.iter().map(|n| n.pitch).min(),
            notes.iter().map(|n| n.pitch).max(),
        ) {
            let span = f32::from(max_p.saturating_sub(min_p) + 1);
            let desired_rows = (span + 8.0).clamp(18.0, 28.0);
            let vzoom = (total_rows / desired_rows).clamp(1.0, 4.0);
            let center = (f32::from(min_p) + f32::from(max_p)) * 0.5;
            let top = center + desired_rows * 0.5;
            (vzoom, top)
        } else {
            // Comfortable chord register (~C3..E5, ~22 readable rows)
            let desired_rows = 22.0_f32;
            ((total_rows / desired_rows).clamp(1.0, 4.0), 76.0)
        };
        let mut viewport = Self {
            zoom,
            vertical_zoom,
            first_beat: 0.0,
            top_pitch,
        };
        viewport.top_pitch = viewport.bounded_top_pitch();
        viewport
    }

    /// Super controls height; Ctrl controls width. Everything else preserves
    /// standard navigation, including Ctrl+wheel and two-finger panning.
    pub fn scroll(&mut self, grid: Grid, beats: f64, event: &ScrollEvent) {
        if event.modifiers.platform {
            self.zoom_vertical_at(grid, event.position, axis_zoom_factor(event, -1.0));
        } else {
            match scroll_navigation(event) {
                Navigation::Zoom(factor) => self.zoom_at(grid, event.position, beats, factor),
                Navigation::Pan { x, y } => self.pan(grid, beats, x, y),
            }
        }
    }

    pub fn visible_rows(&self) -> f32 {
        f32::from(LAST_PITCH - FIRST_PITCH + 1) / self.vertical_zoom
    }

    pub fn row_height(&self, height: f32) -> f32 {
        height / self.visible_rows()
    }

    pub fn bounded_top_pitch(&self) -> f32 {
        self.top_pitch
            .clamp((self.visible_rows() - 1.0).clamp(0.0, 127.0), 127.0)
    }

    /// Scales only the visible pitch range, keeping the musical pitch under the pointer.
    pub fn zoom_vertical_at(&mut self, grid: Grid, position: Point<Pixels>, factor: f64) {
        let height = f32::from(grid.notes.size.height);
        if !factor.is_finite() || factor <= 0.0 || height <= 0.0 {
            return;
        }
        let y = f32::from(position.y - grid.notes.top()).clamp(0.0, height);
        if !y.is_finite() {
            return;
        }
        let anchor = self.bounded_top_pitch() - y / self.row_height(height);
        let min_zoom = f32::from(LAST_PITCH - FIRST_PITCH + 1) / 128.0;
        self.vertical_zoom =
            (f64::from(self.vertical_zoom) * factor).clamp(f64::from(min_zoom), 8.0) as f32;
        self.top_pitch = anchor + y / self.row_height(height);
        self.top_pitch = self.bounded_top_pitch();
    }

    pub fn zoom_at(&mut self, grid: Grid, position: Point<Pixels>, beats: f64, factor: f64) {
        if !factor.is_finite() || factor <= 0.0 || grid.pixels_per_beat <= 0.0 {
            return;
        }
        let x = f64::from(f32::from(position.x - grid.notes.left()))
            .clamp(0.0, f64::from(f32::from(grid.notes.size.width)));
        // Multiple events can arrive before the next frame: use current state,
        // not the offset/scale of the last painted canvas.
        let current_scale = f64::from(f32::from(grid.notes.size.width)) / beats * self.zoom;
        let anchor = self.first_beat + x / current_scale;
        let zoom = (self.zoom * factor).clamp(1.0, 64.0);
        let scale = current_scale * zoom / self.zoom;
        self.zoom = zoom;
        self.first_beat = (anchor - x / scale).clamp(0.0, (beats - beats / zoom).max(0.0));
    }

    pub fn pan(&mut self, grid: Grid, beats: f64, x: f64, y: f64) {
        if grid.pixels_per_beat > 0.0 {
            let scale = f64::from(f32::from(grid.notes.size.width)) / beats * self.zoom;
            self.first_beat =
                (self.first_beat - x / scale).clamp(0.0, (beats - beats / self.zoom).max(0.0));
        }
        let row_height = self.row_height(f32::from(grid.notes.size.height));
        if row_height > 0.0 {
            self.top_pitch = self.bounded_top_pitch() + y as f32 / row_height;
            self.top_pitch = self.bounded_top_pitch();
        }
    }
}

impl DawApp {
    pub(in crate::ui) fn midi_clip_under_beat(&self, beat: f64) -> Option<&MidiClip> {
        let contains = |clip: &MidiClip| {
            !clip.props.muted && beat >= clip.start_beat && beat < clip.end_beat()
        };
        if let Some(clip) = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|clip| contains(clip))
        {
            return Some(clip);
        }
        self.timeline
            .other_midi_clips
            .iter()
            .find(|clip| clip.track == self.cursor_row && contains(clip))
            .or_else(|| {
                self.timeline
                    .other_midi_clips
                    .iter()
                    .find(|clip| contains(clip))
            })
    }

    /// Ensures Arrangement drum clips (including Piano Roll drum edits) play when the playhead
    /// or Piano Roll focus targets a Drum MIDI clip.
    pub(in crate::ui) fn ensure_drum_arrangement_for_roll_playback(&mut self) {
        if self.pattern_editor.session.source == DrumPlaybackSource::Arrangement {
            return;
        }
        let roll_focused = self.workspace_focus.active == Panel::PianoRoll;
        let beat = self.timeline.edit_beat();
        let active_roll_drum = self.timeline.midi_clip.as_ref().is_some_and(|clip| {
            self.clip_routes_to_drums(clip)
                && (roll_focused
                    || (self.piano_roll.open
                        && !clip.props.muted
                        && beat >= clip.start_beat
                        && beat < clip.end_beat()))
        });
        let cursor_edited_drum = self.center_view == CenterView::Arrangement
            && self.midi_clip_under_beat(beat).is_some_and(|clip| {
                self.clip_routes_to_drums(clip)
                    && clip.drum_target.is_some_and(|target| !target.linked)
            });
        if active_roll_drum || cursor_edited_drum {
            self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        }
    }

    /// Switches drum playback to Arrangement after editing a drum clip in the Piano Roll.
    pub(in crate::ui) fn sync_drum_arrangement_after_roll_edit(&mut self) {
        if self.piano_roll.open
            && self.pattern_editor.session.source != DrumPlaybackSource::Arrangement
            && self.timeline.midi_clip.as_ref().is_some_and(|clip| {
                self.clip_routes_to_drums(clip)
                    && clip.drum_target.is_some_and(|target| !target.linked)
            })
        {
            self.pattern_editor.session.source = DrumPlaybackSource::Arrangement;
        }
    }

    /// Start beat for Session/Pattern playback: honors the Arrangement cursor when it sits over
    /// a Piano Roll / MIDI clip (or when the Piano Roll itself is focused) so both play together.
    pub(in crate::ui) fn pattern_play_start_beat(&self) -> f64 {
        let edit = self.timeline.edit_beat();
        if self.midi_clip_under_beat(edit).is_some() {
            return edit;
        }
        if self.workspace_focus.active == Panel::PianoRoll
            && let Some(clip) = self
                .timeline
                .midi_clip
                .as_ref()
                .filter(|clip| !clip.props.muted)
        {
            let source_beat = self.piano_roll.cursor.0 as f64 / PPQ as f64;
            return crate::ui::timeline::Timeline::clip_arrangement_beat(clip, source_beat, edit);
        }
        0.0
    }

    /// Start beat for Arrangement playback triggered from transport or a focused Piano Roll.
    pub(in crate::ui) fn roll_play_start_beat(&self) -> f64 {
        let edit = self.timeline.edit_beat();
        if self.workspace_focus.active == Panel::PianoRoll
            && self.center_view == CenterView::Session
            && let Some(clip) = self
                .timeline
                .midi_clip
                .as_ref()
                .filter(|clip| !clip.props.muted)
            && !(clip.start_beat..clip.end_beat()).contains(&edit)
        {
            let source_beat = self.piano_roll.cursor.0 as f64 / PPQ as f64;
            return crate::ui::timeline::Timeline::clip_arrangement_beat(clip, source_beat, edit);
        }
        edit
    }

    /// Follows the engine's reported position; never schedules notes or advances the clock.
    pub(in crate::ui) fn follow_roll_playhead(&mut self) {
        if !self.piano_roll.open
            || !self.piano_roll.follow
            || self.piano_roll.drag.is_some()
            || self.piano_roll.pitch_drag.is_some()
            || self.piano_roll.paint_stroke.is_some()
        {
            return;
        }
        if let Some(arr_beat) = self.timeline.visual_playhead()
            && let Some(active) = self.timeline.midi_clip.as_ref()
            && !(active.start_beat..active.end_beat()).contains(&arr_beat)
        {
            let track = active.track;
            if let Some(index) = self.timeline.other_midi_clips.iter().position(|clip| {
                clip.track == track
                    && !clip.props.muted
                    && (clip.start_beat..clip.end_beat()).contains(&arr_beat)
            }) {
                let next = self.timeline.other_midi_clips.remove(index);
                let next_id = next.id;
                if let Some(previous) = self.timeline.midi_clip.replace(next) {
                    self.timeline.other_midi_clips.push(previous);
                }
                self.timeline.selected_midi = vec![next_id];
                self.piano_roll.selected = None;
                self.piano_roll.selected_notes.clear();
            }
        }
        let Some(clip) = self.timeline.midi_clip.as_ref() else {
            return;
        };
        let Some(beat) = self.timeline.clip_visual_playhead(clip) else {
            return;
        };
        let beats = clip.pattern_beats();
        let viewport = &mut self.piano_roll.viewport;
        let visible = beats / viewport.zoom;
        if beat < viewport.first_beat || beat >= viewport.first_beat + visible * 0.85 {
            viewport.first_beat = (beat - visible * 0.15).clamp(0.0, (beats - visible).max(0.0));
        }
    }

    pub(in crate::ui) fn scroll_piano_roll(&mut self, event: &ScrollEvent, cx: &mut Context<Self>) {
        if self.action_form.is_some() || self.command_open {
            return;
        }
        if event.modifiers.alt && !event.modifiers.platform && !event.modifiers.control {
            let delta = event.delta.pixel_delta(px(24.0));
            let amount = if delta.y.abs() >= delta.x.abs() {
                delta.y
            } else {
                delta.x
            };
            if self
                .piano_roll
                .split_gesture
                .wheel(f32::from(amount), event.touch_phase)
                && self.script_task.is_none()
            {
                self.execute_script_command("midi.subdivide", cx);
            }
            return;
        }
        self.piano_roll.split_gesture = Default::default();
        let Some(clip) = &self.timeline.midi_clip else {
            return;
        };
        let grid = self.piano_roll.grid.get();
        self.piano_roll
            .viewport
            .scroll(grid, clip.pattern_beats(), event);
    }

    pub(in crate::ui) fn pinch_piano_roll(&mut self, event: &PinchEvent, cx: &mut Context<Self>) {
        if self.action_form.is_some() || self.command_open {
            return;
        }
        if event.modifiers.shift
            && !event.modifiers.control
            && !event.modifiers.platform
            && !event.modifiers.alt
        {
            if self
                .piano_roll
                .split_gesture
                .pinch(event.delta, event.phase)
                && self.script_task.is_none()
            {
                self.execute_script_command("midi.subdivide", cx);
            }
            return;
        }
        self.piano_roll.split_gesture = Default::default();
        if let Some(clip) = &self.timeline.midi_clip
            && let Some(factor) = pinch_factor(event)
        {
            self.piano_roll.viewport.zoom_at(
                self.piano_roll.grid.get(),
                event.position,
                clip.pattern_beats(),
                factor,
            );
        }
    }
}

fn axis_zoom_factor(event: &ScrollEvent, direction: f64) -> f64 {
    let delta = f64::from(f32::from(event.delta.pixel_delta(px(24.0)).y));
    if !delta.is_finite() {
        return 1.0;
    }
    (direction * delta * 0.005).clamp(-2.0, 2.0).exp()
}
