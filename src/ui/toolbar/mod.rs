//! Actions bindable to icons. Queries the headless catalog without duplicating it.
mod catalog;
mod dispatch;
mod persistence;
mod picker;
#[cfg(test)]
mod tests;
pub(in crate::ui) use persistence::restore_bindings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum ToolbarScope {
    Transport,
    PianoRoll,
}

impl ToolbarScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::Transport => "Transport (Free Area)",
            Self::PianoRoll => "Piano Roll (Free Area)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum ToolbarAction {
    Catalog(&'static str),
    RollCatalog(&'static str),
    InsertMidiClip,
    CaptureMidi,
    DuplicateClip,
    ToggleClipMute,
    MidiLearn,
    MidiScan,
    ToggleBypass,
    OpenSettings,
    Record,
    GoToStart,
    ToggleController,
    OpenPalette,
    OpenInstrument,
    OpenPianoRoll,
    DetachInstrument,
    DockInstrument,
    ShowShortcuts,
    TrackMute,
    TrackSolo,
    TrackRecord,
    GainUp,
    GainDown,
    TimelineZoomIn,
    TimelineZoomOut,
    PresetNext,
    PresetPrevious,
    BankNext,
    BankPrevious,
    RollSelect,
    RollDraw,
    RollErase,
    RollPaint,
    RollMute,
    RollBox,
    RollLength,
    RollQuantize,
    RollHumanize,
    RollSubdivide,
    RollGridFiner,
    RollGridCoarser,
    RollCut,
    RollCopy,
    RollPaste,
    RollGhostNotes,
    RollFollow,
    RollVelocities,
    RollHighlightScale,
    RollToggleWindow,
    RollResetView,
    RollClose,
    RollZoomIn,
    RollZoomOut,
    RollTaller,
    RollShorter,
}
