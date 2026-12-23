//! Arrangement navigation state. The canvas lives in paint.rs.
#![deny(clippy::type_complexity)]
#![deny(clippy::fn_params_excessive_bools)]
#![warn(clippy::too_many_lines)]
mod appearance;
mod audio_clips;
mod automation;
pub(in crate::ui) mod automation_follow;
mod clip_edit;
#[cfg(test)]
mod clip_edit_tests;
mod clip_frame;
pub(in crate::ui) mod drum_clips;
mod drum_sync;
mod fades;
#[cfg(test)]
mod gesture_tests;
mod import_preview;
mod interaction;
mod materialize;
mod midi_clips;
mod midi_edit;
mod midi_paint;
mod navigation;
mod overlap;
mod paint;
mod particles;
mod pitch_probe;
pub(in crate::ui) mod repeat;
mod rows;
mod selection;
pub(in crate::ui) use selection::ClipSelection;
mod slip;
mod takes;
#[cfg(test)]
mod tests;
mod time_ruler;
mod track_edit;
mod trim;
pub(in crate::ui) mod viewport;
mod visual_transport;
mod waveform;

use super::DesignSystem;
use crate::audio::AudioClip;
use elevate::musical::clip::MidiClip;
use elevate::musical::time::{Meter, Tempo};
use gpui::{Bounds, Pixels, Point};
use navigation::{LoopDrag, RegionDrag};
pub(in crate::ui) use navigation::{MarkerEdit, beats_to_ticks, loop_beats};
use particles::ParticleTrail;
use std::{cell::Cell, rc::Rc};
use viewport::Viewport;

#[derive(Clone, Copy, PartialEq)]
struct ClipHover {
    id: elevate::musical::clip::ClipId,
    edge: Option<clip_frame::ClipEdge>,
}

impl ClipHover {
    fn edge_for(self, id: elevate::musical::clip::ClipId) -> Option<clip_frame::ClipEdge> {
        (self.id == id).then_some(self.edge).flatten()
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum TimelineArea {
    Ruler,
    TimeRuler,
    Lanes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DragKind {
    Audio,
    Midi,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DragStart {
    Started,
    BlockedByLock,
    NoClipUnderPointer,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::ui) struct LiveRecordPreview {
    pub track: usize,
    pub start_beat: f64,
    pub end_beat: f64,
    pub peak: f32,
    pub counting_in: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipBarHit {
    Inspector(DragKind),
    Mute(DragKind),
    Lock(DragKind),
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct PendingBarHit {
    pub hit: ClipBarHit,
    pub position: Point<Pixels>,
    pub viewport: gpui::Size<Pixels>,
}

#[derive(Clone, Copy)]
struct ClipDrag {
    pointer_origin: Point<Pixels>,
    grab_offset: f64,
    moved: bool,
    kind: DragKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum PendingClipExtract {
    FromGroup(elevate::musical::track::TrackId),
    ToNewTrack,
}

struct GroupDrag {
    anchor_beat: f64,
    anchor_track: usize,
    audio: Vec<(elevate::musical::clip::ClipId, f64, usize)>,
    midi: Vec<(elevate::musical::clip::ClipId, f64, usize)>,
}

pub(crate) struct Timeline {
    pub(in crate::ui) navigation: elevate::project::ArrangementNavigation,
    pub(in crate::ui) automation: elevate::musical::track_automation::ArrangementAutomation,
    pub(in crate::ui) modulation: elevate::musical::modulation::ModulationMatrix,
    pub(in crate::ui) automation_mode: bool,
    pub(in crate::ui) automation_follow_clips: bool,
    pub(in crate::ui) automation_param: elevate::musical::track_automation::AutomationParam,
    pub(in crate::ui) track_automation_params: std::collections::HashMap<
        elevate::musical::track::TrackId,
        elevate::musical::track_automation::AutomationParam,
    >,
    automation_drag: Option<automation::AutomationDrag>,
    automation_hover: Option<automation::AutomationHover>,
    pub(in crate::ui) marker_edit: Option<MarkerEdit>,
    pub(in crate::ui) repeat: Option<repeat::Repeat>,
    pub(in crate::ui) region_tool: bool,
    pub(in crate::ui) time_selection: Option<(i64, i64)>,
    region_drag: Option<RegionDrag>,
    loop_drag: Option<LoopDrag>,
    wave_zoom: f32,
    pub(super) sample_editor: crate::ui::sample_editor::SampleEditor,
    #[cfg(feature = "p2p")]
    pub(in crate::ui) peer_clip: Option<(u64, String)>,
    pub(crate) tempo: Tempo,
    pub(crate) meter: Meter,
    pub(crate) tempo_drag: Option<crate::ui::timing::TempoDrag>,
    pub(crate) layout: Option<crate::ui::track_layout::TrackLayout>,
    clip_drag: Option<ClipDrag>,
    clip_drag_origin: Option<(f64, usize)>,
    group_drag: Option<GroupDrag>,
    pending_extract: Option<PendingClipExtract>,
    pub(in crate::ui) pending_clip_bar: Option<PendingBarHit>,
    pub(in crate::ui) pending_narrow_selection: Option<(DragKind, elevate::musical::clip::ClipId)>,
    trim_drag: Option<trim::TrimDrag>,
    fade_drag: Option<fades::FadeDrag>,
    slip_drag: Option<slip::SlipDrag>,
    pub(in crate::ui) overlap: overlap::Overlap,
    probe: pitch_probe::PitchProbe,
    hover_track: Option<usize>,
    hover_dragging: bool,
    hover_clip: Option<ClipHover>,
    // Provisional clips. Migrate to the project model when introducing multiple clips.
    clip: Option<AudioClip>,
    other_audio_clips: Vec<AudioClip>,
    pub midi_clip: Option<MidiClip>,
    pub other_midi_clips: Vec<MidiClip>,
    // Only an explicit track-header gesture arms the Delete shortcut.
    pub(in crate::ui) keyboard_track_target: Option<elevate::musical::track::TrackId>,
    pub(super) focused_audio: Option<elevate::musical::clip::ClipId>,
    pub selected_audio: Vec<elevate::musical::clip::ClipId>,
    pub selected_midi: Vec<elevate::musical::clip::ClipId>,
    history_dirty: bool,
    midi_gesture: Option<midi_edit::EditDraft>,
    midi_box: Option<midi_edit::SelectionBox>,
    pub(super) midi_clipboard: Vec<(elevate::musical::track::TrackId, MidiClip)>,
    pub(super) audio_clipboard: Vec<(elevate::musical::track::TrackId, AudioClip)>,
    pub(super) automation_clipboard: Vec<automation_follow::TrackAutomationSlice>,
    pub playhead: Option<f64>,
    pub follow_playhead: bool,
    pub(super) last_stop_beat: Option<f64>,
    visual_transport: visual_transport::VisualTransport,
    viewport: Viewport,
    pub snap: viewport::ArrangementSnap,
    snap_last_active: viewport::ArrangementSnap,
    pub snap_bypass: bool,
    edit_beat: f64,
    ruler_bounds: Rc<Cell<Bounds<Pixels>>>,
    time_ruler_bounds: Rc<Cell<Bounds<Pixels>>>,
    lanes_bounds: Rc<Cell<Bounds<Pixels>>>,
    particles: Option<ParticleTrail>,
    snap_guide: crate::ui::components::snap_guide::SnapGuide,
    pub(crate) import_preview: Option<import_preview::ImportPreview>,
    pub(crate) paint_preview: Option<super::paint_sample::PaintPreview>,
}

impl Timeline {
    pub(crate) fn new(pixels_per_beat: f32) -> Self {
        Self {
            navigation: Default::default(),
            automation: Default::default(),
            modulation: Default::default(),
            automation_mode: false,
            automation_follow_clips: true,
            automation_param: elevate::musical::track_automation::AutomationParam::Volume,
            track_automation_params: Default::default(),
            automation_drag: None,
            automation_hover: None,
            marker_edit: None,
            repeat: None,
            region_tool: false,
            time_selection: None,
            region_drag: None,
            loop_drag: None,
            wave_zoom: 1.0,
            #[cfg(feature = "p2p")]
            peer_clip: None,
            sample_editor: Default::default(),
            tempo: Tempo::default(),
            meter: Meter::default(),
            tempo_drag: None,
            layout: None,
            clip_drag: None,
            clip_drag_origin: None,
            group_drag: None,
            pending_extract: None,
            pending_clip_bar: None,
            pending_narrow_selection: None,
            trim_drag: None,
            fade_drag: None,
            slip_drag: None,
            overlap: Default::default(),
            probe: Default::default(),
            hover_track: None,
            hover_dragging: false,
            hover_clip: None,
            clip: None,
            other_audio_clips: Vec::new(),
            midi_clip: None,
            other_midi_clips: Vec::new(),
            keyboard_track_target: None,
            focused_audio: None,
            selected_audio: Vec::new(),
            selected_midi: Vec::new(),
            history_dirty: false,
            midi_gesture: None,
            midi_box: None,
            midi_clipboard: Vec::new(),
            audio_clipboard: Vec::new(),
            automation_clipboard: Vec::new(),
            playhead: None,
            follow_playhead: true,
            last_stop_beat: None,
            visual_transport: Default::default(),
            viewport: Viewport {
                first_beat: 0.0,
                pixels_per_beat: f64::from(pixels_per_beat).clamp(8.0, viewport::MAX_SCALE),
            },
            snap: viewport::ArrangementSnap::Auto,
            snap_last_active: viewport::ArrangementSnap::Auto,
            snap_bypass: false,
            edit_beat: 0.0,
            ruler_bounds: Rc::default(),
            time_ruler_bounds: Rc::default(),
            lanes_bounds: Rc::default(),
            particles: None,
            snap_guide: Default::default(),
            import_preview: None,
            paint_preview: None,
        }
    }
    pub(crate) fn set_scale(&mut self, pixels_per_beat: f32) {
        self.viewport.zoom_at(
            0.0,
            f64::from(pixels_per_beat) / self.viewport.pixels_per_beat,
        );
    }
    pub(crate) fn edit_beat(&self) -> f64 {
        self.edit_beat
    }
    pub(crate) fn set_edit_beat(&mut self, beat: f64) {
        self.edit_beat = beat.max(0.0);
        self.move_cursor(0.0);
    }
    pub(crate) fn position_label(&self) -> String {
        let rounded = (self.playhead.unwrap_or(self.edit_beat) * 100.0).round() / 100.0;
        format!(
            "{}:{:.2}",
            self.meter.bar_at(rounded),
            self.meter.beat_at(rounded)
        )
    }
    pub(crate) fn go_to_start(&mut self) {
        self.edit_beat = 0.0;
        self.viewport.first_beat = 0.0;
    }
    pub(crate) fn move_cursor(&mut self, beats: f64) {
        self.edit_beat = (self.edit_beat + beats).max(0.0);
        self.reveal_arrangement_beat(self.edit_beat);
    }

    /// Pan just enough to show an edit, without seeking playback or moving the cursor.
    pub(in crate::ui) fn reveal_arrangement_beat(&mut self, beat: f64) {
        let width = f64::from(f32::from(self.ruler_bounds.get().size.width));
        if width <= 0.0 {
            return;
        }
        let margin = (width / 4.0).min(self.viewport.pixels_per_beat);
        if self.viewport.x_at(beat) < 0.0 {
            self.viewport.first_beat = beat;
        } else if self.viewport.x_at(beat) > width - margin {
            self.viewport.first_beat =
                (beat - (width - margin) / self.viewport.pixels_per_beat).max(0.0);
        }
    }
    pub(crate) fn zoom_at_cursor(&mut self, factor: f64) {
        let width = f64::from(f32::from(self.ruler_bounds.get().size.width));
        let cursor = self.viewport.x_at(self.edit_beat);
        let anchor = if (0.0..=width).contains(&cursor) {
            cursor
        } else {
            width / 2.0
        };
        self.viewport.zoom_at(anchor, factor);
    }
    fn bounds(&self, area: TimelineArea) -> &Rc<Cell<Bounds<Pixels>>> {
        match area {
            TimelineArea::Ruler => &self.ruler_bounds,
            TimelineArea::TimeRuler => &self.time_ruler_bounds,
            TimelineArea::Lanes => &self.lanes_bounds,
        }
    }
    pub(crate) fn lanes_bounds(&self) -> Bounds<Pixels> {
        self.lanes_bounds.get()
    }
    /// Snap flash still in progress; rendering requests frames while it lasts.
    pub(crate) fn snap_animating(&self) -> bool {
        self.snap_guide.animating()
    }
    pub(crate) fn advance_particles(&mut self, design: &DesignSystem, visible: bool) -> bool {
        if design.playhead_particle_rate == 0.0 || !visible {
            self.particles = None;
            return false;
        }
        let bounds = self.lanes_bounds.get();
        let width = f64::from(f32::from(bounds.size.width));
        let playhead = self
            .playhead
            .filter(|beat| (0.0..width).contains(&self.viewport.x_at(*beat)));
        self.particles.get_or_insert_default().advance(
            playhead,
            f64::from(f32::from(bounds.size.height)),
            design,
        )
    }

    /// Active grid step in beats (`0.0` when snap is Off or temporarily bypassed).
    pub(in crate::ui) fn active_grid_step(&self) -> f64 {
        if self.snap_bypass {
            return 0.0;
        }
        self.snap.step_beats(self.viewport.grid_step(), self.meter)
    }

    /// Resolves `(Option<track_index>, quantized_or_free_beat, grid_step)` for Paint Sample.
    pub(in crate::ui) fn paint_beat_and_track(
        &self,
        position: Point<Pixels>,
        track_height: f32,
        track_count: usize,
        bypass_snap: bool,
    ) -> Option<(Option<usize>, f64, f64)> {
        let raw_beat = self.beat_at_position(position, TimelineArea::Lanes)?;
        let step = if bypass_snap {
            0.0
        } else {
            self.active_grid_step()
        };
        let (beat, step) = super::paint_sample::quantize_paint_beat(raw_beat, step);
        let bounds = self.lanes_bounds.get();
        let track = self
            .row_at_y(f32::from(position.y - bounds.top()), track_height)
            .map(|row| row.track)
            .filter(|&track| track < track_count);
        Some((track, beat, step))
    }

    pub(in crate::ui) fn toggle_snap(&mut self) {
        if self.snap == viewport::ArrangementSnap::Off {
            self.snap = if self.snap_last_active == viewport::ArrangementSnap::Off {
                viewport::ArrangementSnap::Auto
            } else {
                self.snap_last_active
            };
        } else {
            self.snap_last_active = self.snap;
            self.snap = viewport::ArrangementSnap::Off;
        }
    }

    pub(in crate::ui) fn cycle_snap(&mut self) {
        let next = self.snap.next();
        self.snap = next;
        if next != viewport::ArrangementSnap::Off {
            self.snap_last_active = next;
        }
    }

    pub(in crate::ui) fn follow_arrangement_playhead(&mut self) {
        if !self.follow_playhead
            || self.holds_clip_layout()
            || self.region_drag.is_some()
            || self.loop_drag.is_some()
            || self.automation_drag.is_some()
            || self.fade_drag.is_some()
        {
            return;
        }
        let Some(beat) = self.playhead else {
            return;
        };
        let width = f64::from(f32::from(self.lanes_bounds.get().size.width));
        if width <= 0.0 || self.viewport.pixels_per_beat <= 0.0 {
            return;
        }
        let visible_beats = width / self.viewport.pixels_per_beat;
        if beat < self.viewport.first_beat
            || beat >= self.viewport.first_beat + visible_beats * 0.88
        {
            self.viewport.first_beat = (beat - visible_beats * 0.15).max(0.0);
        }
    }
}
