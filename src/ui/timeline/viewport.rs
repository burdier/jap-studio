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
            Self::ThirtySecond => Self::TripletEighth,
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
