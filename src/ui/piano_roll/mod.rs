//! Visual state of the piano roll. Content remains a `MidiClip` in ticks.
pub(in crate::ui) mod accent;
mod actions;
mod audition;
mod choices;
pub(in crate::ui) mod chord;
pub(in crate::ui) mod chord_sequence;
mod clipboard;
mod commands;
mod control_actions;
mod drag;
mod edit;
pub(in crate::ui) mod geometry;
mod grid_actions;
pub(in crate::ui) mod groove;
mod keyboard;
pub(in crate::ui) mod lane;
mod live_keys;
pub(in crate::ui) mod motion;
pub(in crate::ui) mod navigation;
#[cfg(test)]
mod navigation_tests;
mod paint;
pub(super) mod pitch;
mod pointer;
mod properties;
mod push;
pub(in crate::ui) mod score;
mod selection;
mod window;

pub(in crate::ui) use crate::ui::components::curve_overlay::shapes::{ContourShape, LanePreset};
pub(in crate::ui) use lane::{RollLane, RollLaneMenu};

/// Scope of a lane pattern.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(in crate::ui) enum LaneScope {
    /// A single shape across all notes.
    #[default]
    All,
    /// The shape resets and repeats on each bar.
    PerBar,
    /// Only the bar where the user right-clicked.
    ThisBar,
}

impl LaneScope {
    pub const ALL: [Self; 3] = [Self::All, Self::PerBar, Self::ThisBar];
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::PerBar => "Each bar",
            Self::ThisBar => "This bar",
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct LaneSpanDrag {
    pub origin: Point<Pixels>,
    pub current: Point<Pixels>,
    pub tension: f32,
}

use elevate::musical::{
    model::{NoteId, Pattern},
    time::Tick,
};
use geometry::Grid;
use gpui::{Pixels, Point};
use navigation::RollViewport;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum RollTool {
    #[default]
    Select,
    Draw,
    Erase,
    Paint,
    Mute,
    Box,
    EraseRegion,
    Length,
    Pitch,
}

pub(super) enum RollDrag {
    Box {
        origin: Point<Pixels>,
        current: Point<Pixels>,
        erase: bool,
        additive: Vec<NoteId>,
    },
    Move {
        origin: Point<Pixels>,
        current: Point<Pixels>,
        original: Pattern,
        notes: Vec<NoteId>,
        duplicate: bool,
    },
    Length {
        origin: Point<Pixels>,
        current: Point<Pixels>,
        original: Pattern,
        notes: Vec<NoteId>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum MpePreset {
    GlideUp2,
    GlideDown2,
    GlideUp12,
    GlideDown12,
    Scoop,
    Fall,
    VibratoSubtle,
    VibratoWide,
    LegatoSlide,
    QuantizePitch,
    InvertPitch,
    ClearPitch,
}

#[derive(Clone, Copy)]
pub(super) enum RollAction {
    Form(&'static str),
    Tool(RollTool),
    GhostNotes,
    Follow,
    Velocities,
    SetLane(RollLane),
    CycleLaneContour,
    SetLaneContour(ContourShape),
    SetLaneScope(LaneScope),
    ApplyLanePreset(LanePreset),
    HighlightScale,
    ResetView,
    ZoomWidth(f64),
    ZoomHeight(f64),
    ToggleWindow,
    Close,
    PreviousClip,
    NextClip,
    Quantize,
    Humanize,
    Gate,
    Swing,
    ClampScale,
    ScaleLock,
    Legato,
    Velocity,
    Random,
    ChooseDrawLength,
    ChooseRoot,
    ChooseScale,
    ToggleScaleKeyboard,
    NoteNames,
    ChooseLane,
    TrackSolo,
    ToggleClipLoop,
    ToggleClipMute,
    ChooseClipColor,
    ChooseClip,
    OpenSettings,
    InspectorTab(u8),
    ToggleEdits,
    ToggleToy,
    ToggleFlujoPanel,
    Flujo(accent::Edit),
    GrooveAudio,
    Groove(groove::Edit),
    Subdivide,
    GridFiner,
    GridCoarser,
    HumanizeAmount(u8),
    Copy,
    Cut,
    Paste,
    SelectAll,
    ClearSelection,
    DeleteSelection,
    ChordDegree(u8),
    ChordColor(u8),
    ChordColorAll,
    ChordVoicing(u8),
    ChordToggleBass,
    ChordToggleMidiMode,
    ChordInversion(i8),
    ChordStrum(i16),
    ChordInsertAtCursor,
    ChordApplySelection,
    ChordRecoverMidi,
    ChordSequenceUnit(chord_sequence::ChordUnit),
    ChordSequenceSlot(usize),
    ChordSequenceReplace(usize),
    ChordSequenceClear(usize),
    ChordSequenceInvert(usize, i8),
    ChordSequenceResize(i8),
    ChordSequenceInsert,
    MpePreset(MpePreset),
    MpeSetSlide(u8),
    MpeSetPressure(u8),
    MpeOpenLane(RollLane),
}

pub(super) struct PianoRoll {
    pub score: score::Staff,
    pub open: bool,
    pub opened_clip: Option<elevate::musical::clip::MidiClip>,
    pub tool: RollTool,
    pub cursor: Tick,
    pub selected: Option<NoteId>,
    pub selected_notes: Vec<NoteId>,
    pub hovered_note: Option<NoteId>,
    pub hovered_resize_edge: bool,
    pub drag: Option<RollDrag>,
    pub pitch_drag: Option<pitch::PitchDrag>,
    pub motion: Rc<RefCell<motion::NoteMotion>>,
    push: Option<push::PushGesture>,
    push_error: Option<String>,
    pub snap_guide: crate::ui::components::snap_guide::SnapGuide,
    pub accent_drag: Option<(
        elevate::musical::clip::ClipId,
        elevate::musical::flujo::Control,
    )>,
    pub control_drag: bool,
    pub selected_control: Option<u64>,
    pub paint_stroke: Option<std::collections::HashSet<(i64, u8)>>,
    pub ghost_notes: bool,
    pub follow: bool,
    pub follow_keys: bool,
    pub unrouted_keys: [u16; 128],
    pub velocities: bool,
    pub active_lane: RollLane,
    pub lane_contour: ContourShape,
    pub lane_span: Option<LaneSpanDrag>,
    pub lane_menu: Option<RollLaneMenu>,
    /// Position of the pattern menu (right-click in the note properties lane).
    pub lane_preset_menu: Option<Point<Pixels>>,
    pub lane_scope: LaneScope,
    /// Beat under the right-click, for `LaneScope::ThisBar`.
    pub lane_preset_beat: f64,
    pub choices: Option<choices::RollChoices>,
    pub highlight_scale: bool,
    pub scale_lock: bool,
    pub show_scale_keyboard: bool,
    pub show_note_names: bool,
    pub inspector_tab: u8,
    pub edit_tools: bool,
    pub groove: groove::Pool,
    pub show_band: bool,
    pub flow_advanced: bool,
    pub chord_pad: chord::ChordPadState,
    pub chord_sequence: chord_sequence::ChordSequenceState,
    pub arp: elevate::musical::arp::ArpSpec,
    pub arp_drag_from: Option<usize>,
    pub arp_drag_over: Option<usize>,
    pub draw_length: elevate::musical::grid::NoteGrid,
    pub scale_root: u8,
    pub scale_minor: bool,
    pub humanize_amount: u8,
    pub resolution: elevate::musical::grid::NoteGrid,
    split_gesture: grid_actions::SplitGesture,
    pub grid: Rc<Cell<Grid>>,
    pub viewport: RollViewport,
    /// Note currently being auditioned from the side keyboard or a Piano Roll note.
    audition_note: Option<(audition::RollAuditionTarget, u8)>,
    /// Whether the user is dragging across the side keyboard keys (glissando).
    pub keyboard_dragging: bool,
    /// Whether the user is scrubbing/dragging the Piano Roll timeline ruler.
    pub ruler_drag: bool,
    pub hint: String,
    pub copied_notes: Vec<(elevate::musical::model::NoteEvent, bool)>,
}

impl PianoRoll {
    pub(in crate::ui) fn audition_pitch(&self) -> Option<u8> {
        self.audition_note.map(|(_, pitch)| pitch)
    }
}

impl Default for PianoRoll {
    fn default() -> Self {
        Self {
            open: false,
            score: Default::default(),
            opened_clip: None,
            tool: RollTool::Select,
            cursor: Tick(0),
            selected: None,
            selected_notes: Vec::new(),
            hovered_note: None,
            hovered_resize_edge: false,
            drag: None,
            pitch_drag: None,
            motion: Rc::default(),
            push: None,
            push_error: None,
            snap_guide: Default::default(),
            paint_stroke: None,
            accent_drag: None,
            control_drag: false,
            selected_control: None,
            ghost_notes: true,
            follow: true,
            follow_keys: true,
            unrouted_keys: [0; 128],
            velocities: true,
            active_lane: RollLane::Velocity,
            lane_contour: ContourShape::Smooth,
            lane_span: None,
            lane_menu: None,
            lane_preset_menu: None,
            lane_scope: LaneScope::All,
            lane_preset_beat: 0.0,
            choices: None,
            highlight_scale: true,
            scale_lock: false,
            show_scale_keyboard: true,
            show_note_names: false,
            inspector_tab: 0,
            edit_tools: false,
            groove: Default::default(),
            show_band: true,
            flow_advanced: false,
            chord_pad: Default::default(),
            chord_sequence: Default::default(),
            arp: Default::default(),
            arp_drag_from: None,
            arp_drag_over: None,
            draw_length: elevate::musical::grid::NoteGrid::new(8).expect("1/8 grid"),
            scale_root: 0,
            scale_minor: true,
            humanize_amount: 50,
            resolution: Default::default(),
            split_gesture: Default::default(),
            grid: Rc::default(),
            viewport: RollViewport::default(),
            audition_note: None,
            keyboard_dragging: false,
            ruler_drag: false,
            hint: "Alt+1/2: grid · Alt+wheel / Shift+pinch: subdivide · Ctrl+wheel: zoom".into(),
            copied_notes: Vec::new(),
        }
    }
}

impl PianoRoll {
    pub fn pitch_scale(&self) -> elevate::musical::scale::PitchScale {
        let intervals = if self.scale_minor {
            elevate::musical::scale::PitchScale::C_NATURAL_MINOR.intervals
        } else {
            (1 << 0) | (1 << 2) | (1 << 4) | (1 << 5) | (1 << 7) | (1 << 9) | (1 << 11)
        };
        elevate::musical::scale::PitchScale {
            root: self.scale_root,
            intervals,
        }
    }
}
