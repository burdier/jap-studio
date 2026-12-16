//! Purely visual beat ↔ pixel transform. Does not drive the transport.
use crate::ui::time_grid::TimeGrid;
use elevate::musical::time::{Meter, PPQ};

pub(super) const MAX_SCALE: f64 = 32_768.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum ArrangementSnap {
    #[default]
    Auto,
    Bar,
    Beat,
    Eighth,
    Sixteenth,
    ThirtySecond,
    SixtyFourth,
    TripletEighth,
    Off,
}

impl ArrangementSnap {
    pub fn next(self) -> Self {
        match self {
            Self::Auto => Self::Bar,
            Self::Bar => Self::Beat,
            Self::Beat => Self::Eighth,
            Self::Eighth => Self::Sixteenth,
            Self::Sixteenth => Self::ThirtySecond,
            Self::ThirtySecond => Self::SixtyFourth,
            Self::SixtyFourth => Self::TripletEighth,
            Self::TripletEighth | Self::Off => Self::Auto,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Bar => "Bar",
            Self::Beat => "1/4",
            Self::Eighth => "1/8",
            Self::Sixteenth => "1/16",
            Self::ThirtySecond => "1/32",
            Self::SixtyFourth => "1/64",
            Self::TripletEighth => "1/8T",
            Self::Off => "Off",
        }
    }

    pub fn step_beats(self, auto_step: f64, meter: Meter) -> f64 {
        match self {
            Self::Auto => auto_step,
            Self::Bar => meter.beats_per_bar(),
            Self::Beat => 1.0,
            Self::Eighth => 0.5,
            Self::Sixteenth => 0.25,
            Self::ThirtySecond => 0.125,
            Self::SixtyFourth => 0.0625,
            Self::TripletEighth => 1.0 / 3.0,
            Self::Off => 0.0,
        }
    }

    pub fn marks_ticks(self, meter: Meter) -> (Option<i64>, bool) {
        match self {
            Self::Auto | Self::Off => (None, false),
            Self::Bar => (Some(meter.ticks_per_bar()), false),
            Self::Beat => (Some(PPQ), false),
            Self::Eighth => (Some(PPQ / 2), false),
            Self::Sixteenth => (Some(PPQ / 4), false),
            Self::ThirtySecond => (Some(PPQ / 8), false),
            Self::SixtyFourth => (Some(PPQ / 16), false),
            Self::TripletEighth => (Some(PPQ / 3), true),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Viewport {
    pub first_beat: f64,
    pub pixels_per_beat: f64,
}
impl Viewport {
    pub fn beat_at(&self, x: f64) -> f64 {
        self.grid().beat_at(x)
    }
    pub fn x_at(&self, beat: f64) -> f64 {
        self.grid().x_at(beat)
    }
    pub fn grid(&self) -> TimeGrid {
        TimeGrid {
            first_beat: self.first_beat,
            pixels_per_beat: self.pixels_per_beat,
        }
    }
    pub fn zoom_at(&mut self, x: f64, factor: f64) {
        if !x.is_finite() || !factor.is_finite() || factor <= 0.0 {
            return;
        }
        let anchor = self.beat_at(x);
        self.pixels_per_beat = (self.pixels_per_beat * factor).clamp(8.0, MAX_SCALE);
        self.first_beat = (anchor - x / self.pixels_per_beat).max(0.0);
    }
    pub fn grid_step(&self) -> f64 {
        self.grid().grid_step()
    }
}

impl super::Timeline {
    pub(in crate::ui) fn arrangement_visible_beats(&self) -> f64 {
        let width = f64::from(f32::from(self.lanes_bounds.get().size.width));
        if width <= 1.0 || self.viewport.pixels_per_beat <= 0.0 {
            16.0
        } else {
            (width / self.viewport.pixels_per_beat).max(0.25)
        }
    }

    pub(in crate::ui) fn arrangement_content_end_beat(&self) -> f64 {
        let bpm = self.tempo.bpm();
        let mut max_end = 0.0_f64;
        for clip in self.clip.iter().chain(&self.other_audio_clips) {
            max_end = max_end.max(clip.end_beat(bpm));
        }
        for clip in self.midi_clip.iter().chain(&self.other_midi_clips) {
            max_end = max_end.max(clip.end_beat());
        }
        max_end = max_end.max(self.edit_beat);
        if let Some(ph) = self.playhead {
            max_end = max_end.max(ph);
        }
        if let Some((_, end)) = self.navigation.loop_region {
            max_end = max_end.max(end as f64 / PPQ as f64);
        }
        if let Some((_, end)) = self.time_selection {
            max_end = max_end.max(end as f64 / PPQ as f64);
        }
        let bar = self.meter.beats_per_bar().max(1.0);
        let padded = (max_end + bar * 4.0).max(bar * 16.0);
        let visible_end = self.viewport.first_beat + self.arrangement_visible_beats();
        padded.max(visible_end)
    }

    pub(in crate::ui) fn overview_viewport_window(&self) -> (f64, f64, f64, f64) {
        let visible = self.arrangement_visible_beats();
        let total = self.arrangement_content_end_beat().max(visible);
        (
            self.viewport.first_beat,
            visible,
            total,
            self.viewport.pixels_per_beat,
        )
    }

    pub(in crate::ui) fn overview_clip_spans(&self) -> Vec<(f64, f64, usize)> {
        let bpm = self.tempo.bpm();
        let mut spans = Vec::new();
        for clip in self.clip.iter().chain(&self.other_audio_clips) {
            if !clip.props.muted {
                spans.push((clip.start_beat, clip.end_beat(bpm), clip.track));
            }
        }
        for clip in self.midi_clip.iter().chain(&self.other_midi_clips) {
            if !clip.props.muted {
                spans.push((clip.start_beat, clip.end_beat(), clip.track));
            }
        }
        spans
    }

    /// Pans horizontally and zooms vertically (Ableton Live overview bar gesture).
    pub(in crate::ui) fn pan_and_zoom_from_overview(
        &mut self,
        start_first: f64,
        start_ppb: f64,
        total_beats: f64,
        rail_width: f32,
        dx: f32,
        dy: f32,
    ) {
        let rail_w = f64::from(rail_width.max(1.0));
        let lanes_w = f64::from(f32::from(self.lanes_bounds.get().size.width)).max(1.0);
        let delta_beats = (f64::from(dx) / rail_w) * total_beats;
        let zoom_factor = (f64::from(dy) * 0.012).clamp(-3.0, 3.0).exp();
        let new_ppb = (start_ppb * zoom_factor).clamp(8.0, MAX_SCALE);
        let old_vis = lanes_w / start_ppb.max(1.0);
        let new_vis = lanes_w / new_ppb;
        let center = start_first + old_vis * 0.5 + delta_beats;
        if self.playhead.is_some() && (dx.abs() > 2.0 || dy.abs() > 2.0) {
            self.follow_playhead = false;
        }
        self.viewport.pixels_per_beat = new_ppb;
        self.viewport.first_beat = (center - new_vis * 0.5).max(0.0);
    }

    pub(in crate::ui) fn jump_overview_to_fraction(&mut self, frac: f64, total_beats: f64) {
        let vis = self.arrangement_visible_beats();
        let target = (frac.clamp(0.0, 1.0) * total_beats - vis * 0.5).max(0.0);
        if self.playhead.is_some() {
            self.follow_playhead = false;
        }
        self.viewport.first_beat = target;
    }

    pub(in crate::ui) fn fit_arrangement_to_content(&mut self) {
        let bpm = self.tempo.bpm();
        let mut max_end = 0.0_f64;
        for clip in self.clip.iter().chain(&self.other_audio_clips) {
            max_end = max_end.max(clip.end_beat(bpm));
        }
        for clip in self.midi_clip.iter().chain(&self.other_midi_clips) {
            max_end = max_end.max(clip.end_beat());
        }
        let bar = self.meter.beats_per_bar().max(1.0);
        let target_beats = if max_end > 0.0 {
            (max_end + bar).max(bar * 4.0)
        } else {
            bar * 8.0
        };
        let lanes_w = f64::from(f32::from(self.lanes_bounds.get().size.width)).max(1.0);
        self.viewport.first_beat = 0.0;
        self.viewport.pixels_per_beat = (lanes_w / target_beats).clamp(8.0, MAX_SCALE);
    }
}
