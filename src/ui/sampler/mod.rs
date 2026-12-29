//! Device controller/view; the instrument and its voices stay outside GPUI.
mod audio;
mod candidate_view;
mod candidates;
mod chop;
mod chop_view;
mod controls;
mod hilo;
mod input;
mod prepare;
mod view;
mod waveform;

pub(in crate::ui) use crate::audio::drum_candidates::match_distance;
use crate::ui::timeline::DragKind;
use gpui::{Bounds, Pixels, Task};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum WaveHandle {
    Start,
    End,
    LoopStart,
    LoopEnd,
    SlideRange,
    Cut(usize),
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct WaveDrag {
    pub handle: WaveHandle,
    pub bounds: Bounds<Pixels>,
    pub anchor_pct: f32,
    pub initial_start: f32,
    pub initial_end: f32,
}

#[derive(Default)]
pub(super) struct SamplerUi {
    pub drums: candidates::DrumSearch,
    pub busy: bool,
    pub replacing: Option<elevate::musical::model::InstrumentId>,
    pub pending: std::collections::VecDeque<elevate::musical::model::InstrumentId>,
    pub task: Option<Task<()>>,
    /// Debounce sensitivity per instrument without interrupting sample loads.
    pub chop_analysis:
        std::collections::HashMap<elevate::musical::model::InstrumentId, (u8, Task<()>)>,
    pub picker: Option<Task<()>>,
    pub drag: Option<(usize, Pixels, f32)>,
    pub wave_drag: Option<WaveDrag>,
    /// Visible percentage range `(v0, v1)` within `0..=100`; `None` = full view.
    pub wave_zoom: Option<(f32, f32)>,
    pub wave_hover: Option<f32>,
    /// Active band in the combined curve: 0 = Filter, 1 = Low, 2 = Mid, 3 = High.
    pub eq_band: u8,
    /// On-screen bounds of the Hay Sampler panel for dropping Arrangement clips.
    pub panel_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Type of Arrangement clip currently hovering over the Hay Sampler panel.
    pub drop_hover: Option<DragKind>,
}

impl SamplerUi {
    pub fn visible_range(&self) -> (f32, f32) {
        self.wave_zoom
            .filter(|(a, b)| b - a >= 0.5)
            .unwrap_or((0.0, 100.0))
    }
}
