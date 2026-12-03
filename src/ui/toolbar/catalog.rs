//! Toolbar metadata and action discovery from the existing catalog.
use super::{ToolbarAction, ToolbarScope};
use elevate::catalog::{self, CatalogAction, EntryKind};

use super::ToolbarAction as A;
use super::ToolbarScope::{PianoRoll as R, Transport as T};

const LOCAL_ACTIONS: &[(ToolbarAction, ToolbarScope, &str, &str)] = &[
    (A::InsertMidiClip, T, "Insert MIDI clip", "+MIDI"),
    (A::CaptureMidi, T, "Capture retrospective MIDI", "Capture"),
    (A::DuplicateClip, T, "Duplicate clip", "Duplicate"),
    (A::ToggleClipMute, T, "Toggle clip mute", "Mute clip"),
    (A::MidiLearn, T, "Toggle MIDI Learn (CC)", "Learn"),
    (A::MidiScan, T, "Scan USB MIDI", "USB"),
    (A::ToggleBypass, T, "Toggle FX bypass", "Bypass"),
    (A::OpenSettings, T, "Open settings", "Settings"),
    (A::Record, T, "Start / stop MIDI recording", "Record"),
    (A::GoToStart, T, "Return to start", "Start"),
    (
        A::ToggleController,
        T,
        "Toggle computer MIDI keyboard",
        "MIDI Keys",
    ),
    (
        A::OpenPalette,
        T,
        "Open instrument and action search",
        "Search",
    ),
    (A::OpenInstrument, T, "Open instrument", "Instrument"),
    (
        A::OpenPianoRoll,
        T,
        "Edit MIDI clip in Piano Roll",
        "Piano Roll",
    ),
    (
        A::DetachInstrument,
        T,
        "Detach instrument window",
        "Detach inst.",
    ),
    (
        A::DockInstrument,
        T,
        "Dock instrument window",
        "Dock inst.",
    ),
    (A::ShowShortcuts, T, "Show keyboard shortcuts", "Shortcuts"),
    (
        A::TrackMute,
        T,
        "Toggle mute on selected track",
        "Mute track",
    ),
    (
        A::TrackSolo,
        T,
        "Toggle solo on selected track",
        "Solo",
    ),
    (
        A::TrackRecord,
        T,
        "Toggle record arm on selected track",
        "Arm track",
    ),
    (A::GainUp, T, "Increase master volume", "Vol +"),
    (A::GainDown, T, "Decrease master volume", "Vol −"),
    (
        A::TimelineZoomIn,
        T,
        "Arrangement: zoom in at cursor",
        "Zoom +",
    ),
    (
        A::TimelineZoomOut,
        T,
        "Arrangement: zoom out from cursor",
        "Zoom −",
    ),
    (
        A::PresetNext,
        T,
        "Instrument: next preset",
        "Preset +",
    ),
    (
        A::PresetPrevious,
        T,
        "Instrument: previous preset",
        "Preset −",
    ),
    (A::BankNext, T, "Instrument: next bank", "Bank +"),
    (A::BankPrevious, T, "Instrument: previous bank", "Bank −"),
    (A::RollSelect, R, "Piano Roll: select (V)", "Sel"),
    (A::RollDraw, R, "Piano Roll: draw note", "Draw"),
    (A::RollErase, R, "Piano Roll: erase note", "Erase"),
    (
        A::RollPaint,
        R,
        "Piano Roll: paint note or velocity",
        "Paint",
    ),
    (A::RollMute, R, "Piano Roll: mute note", "Mute"),
    (A::RollQuantize, R, "Piano Roll: quantize notes (Q)", "Q"),
    (A::RollHumanize, R, "Piano Roll: humanize notes (H)", "H"),
    (
        A::RollSubdivide,
        R,
        "Piano Roll: subdivide notes to grid",
        "Subdivide",
    ),
    (
        A::RollGridFiner,
        R,
        "Piano Roll: finer grid (Alt+1)",
        "Grid +",
    ),
    (
        A::RollGridCoarser,
        R,
        "Piano Roll: coarser grid (Alt+2)",
        "Grid −",
    ),
    (A::RollCut, R, "Piano Roll: cut note", "Cut"),
    (A::RollCopy, R, "Piano Roll: copy note", "Copy"),
    (A::RollPaste, R, "Piano Roll: paste note", "Paste"),
    (A::RollBox, R, "Piano Roll: box select", "Box"),
    (A::RollLength, R, "Piano Roll: resize note", "Length"),
    (A::RollGhostNotes, R, "Piano Roll: ghost notes", "Ghost"),
    (A::RollFollow, R, "Piano Roll: follow playhead", "Follow"),
    (
        A::RollVelocities,
        R,
        "Piano Roll: velocity lane",
        "Vel",
    ),
    (
        A::RollHighlightScale,
        R,
        "Piano Roll: highlight scale",
        "Scale",
    ),
    (
        A::RollToggleWindow,
        R,
        "Piano Roll: detach / dock window",
        "Window",
    ),
    (
        A::RollResetView,
        R,
        "Piano Roll: fit view (0)",
        "Fit",
    ),
    (
        A::RollClose,
        R,
        "Piano Roll: close / return to panel",
        "Close",
    ),
    (
        A::RollZoomIn,
        R,
        "Piano Roll: increase note width",
        "Width +",
    ),
    (
        A::RollZoomOut,
        R,
        "Piano Roll: decrease note width",
        "Width −",
    ),
    (
        A::RollTaller,
        R,
        "Piano Roll: increase row height",
        "Height +",
    ),
    (
        A::RollShorter,
        R,
        "Piano Roll: decrease row height",
        "Height −",
    ),
];

impl ToolbarAction {
    pub fn from_catalog(id: &'static str) -> Self {
        match id {
            "action.clip.duplicate" => Self::DuplicateClip,
            "action.clip.mute" => Self::ToggleClipMute,
            _ => Self::Catalog(id),
        }
    }

    fn from_roll_catalog(id: &'static str) -> Self {
        match id {
            "action.midi.tool.select" => Self::RollSelect,
            "action.midi.tool.draw" => Self::RollDraw,
            "action.midi.tool.erase" => Self::RollErase,
            "action.midi.tool.paint" => Self::RollPaint,
            "action.midi.tool.mute" => Self::RollMute,
            "action.midi.tool.box" => Self::RollBox,
            "action.midi.tool.length" => Self::RollLength,
            "action.midi.copy" => Self::RollCopy,
            "action.midi.cut" => Self::RollCut,
            "action.midi.paste" => Self::RollPaste,
            "action.midi.quantize" => Self::RollQuantize,
            "action.midi.humanize" => Self::RollHumanize,
            "action.midi.subdivide" => Self::RollSubdivide,
            "action.midi.grid.finer" => Self::RollGridFiner,
            "action.midi.grid.coarser" => Self::RollGridCoarser,
            "action.midi.ghost" => Self::RollGhostNotes,
            "action.midi.follow" => Self::RollFollow,
            "action.midi.velocities" => Self::RollVelocities,
            "action.midi.scale.highlight" => Self::RollHighlightScale,
            "action.midi.window" => Self::RollToggleWindow,
            "action.midi.close" => Self::RollClose,
            "action.midi.view.reset" => Self::RollResetView,
            "action.midi.view.zoom.in" => Self::RollZoomIn,
            "action.midi.view.zoom.out" => Self::RollZoomOut,
            "action.midi.view.taller" => Self::RollTaller,
            "action.midi.view.shorter" => Self::RollShorter,
            _ => Self::RollCatalog(id),
        }
    }

    pub(in crate::ui) fn profile_key(self) -> Option<String> {
        match self {
            Self::Catalog(id) => Some(format!("catalog/{id}")),
            Self::RollCatalog(id) => Some(format!("roll/{id}")),
            _ => self.local_profile_key().map(|key| format!("local/{key}")),
        }
    }

    pub(in crate::ui) fn from_profile_key(scope: ToolbarScope, key: &str) -> Option<Self> {
        let action = if let Some(id) = key.strip_prefix("catalog/") {
            if scope != ToolbarScope::Transport {
                return None;
            }
            let entry = catalog::find(id)?;
            if entry.kind != EntryKind::Action || !matches!(entry.action, CatalogAction::Invoke(_))
            {
                return None;
            }
            Self::from_catalog(entry.id)
        } else if let Some(id) = key.strip_prefix("roll/") {
            if scope != ToolbarScope::PianoRoll {
                return None;
            }
            let entry = catalog::find(id)?;
            if entry.kind != EntryKind::Action
                || !id.starts_with("action.midi.")
                || !matches!(entry.action, CatalogAction::Invoke(_))
            {
                return None;
            }
            Self::from_roll_catalog(entry.id)
        } else if let Some(id) = key.strip_prefix("local/") {
            LOCAL_ACTIONS
                .iter()
                .find(|(action, target, _, _)| {
                    *target == scope && (*action).local_profile_key() == Some(id)
                })
                .map(|(action, _, _, _)| *action)?
        } else {
            return None;
        };
        (action.scope() == scope).then_some(action)
    }

    fn local_profile_key(self) -> Option<&'static str> {
        Some(match self {
            Self::InsertMidiClip => "insert_midi_clip",
            Self::CaptureMidi => "capture_midi",
            Self::DuplicateClip => "duplicate_clip",
            Self::ToggleClipMute => "toggle_clip_mute",
            Self::MidiLearn => "midi_learn",
            Self::MidiScan => "midi_scan",
            Self::ToggleBypass => "toggle_bypass",
            Self::OpenSettings => "open_settings",
            Self::Record => "record",
            Self::GoToStart => "go_to_start",
            Self::ToggleController => "toggle_controller",
            Self::OpenPalette => "open_palette",
            Self::OpenInstrument => "open_instrument",
            Self::OpenPianoRoll => "open_piano_roll",
            Self::DetachInstrument => "detach_instrument",
            Self::DockInstrument => "dock_instrument",
            Self::ShowShortcuts => "show_shortcuts",
            Self::TrackMute => "track_mute",
            Self::TrackSolo => "track_solo",
            Self::TrackRecord => "track_record",
            Self::GainUp => "gain_up",
            Self::GainDown => "gain_down",
            Self::TimelineZoomIn => "timeline_zoom_in",
            Self::TimelineZoomOut => "timeline_zoom_out",
            Self::PresetNext => "preset_next",
            Self::PresetPrevious => "preset_previous",
            Self::BankNext => "bank_next",
            Self::BankPrevious => "bank_previous",
            Self::RollSelect => "roll_select",
            Self::RollDraw => "roll_draw",
            Self::RollErase => "roll_erase",
            Self::RollPaint => "roll_paint",
            Self::RollMute => "roll_mute",
            Self::RollBox => "roll_box",
            Self::RollLength => "roll_length",
            Self::RollQuantize => "roll_quantize",
            Self::RollHumanize => "roll_humanize",
            Self::RollSubdivide => "roll_subdivide",
            Self::RollGridFiner => "roll_grid_finer",
            Self::RollGridCoarser => "roll_grid_coarser",
            Self::RollCut => "roll_cut",
            Self::RollCopy => "roll_copy",
            Self::RollPaste => "roll_paste",
            Self::RollGhostNotes => "roll_ghost_notes",
            Self::RollFollow => "roll_follow",
            Self::RollVelocities => "roll_velocities",
            Self::RollHighlightScale => "roll_highlight_scale",
            Self::RollToggleWindow => "roll_toggle_window",
            Self::RollResetView => "roll_reset_view",
            Self::RollClose => "roll_close",
            Self::RollZoomIn => "roll_zoom_in",
            Self::RollZoomOut => "roll_zoom_out",
            Self::RollTaller => "roll_taller",
            Self::RollShorter => "roll_shorter",
            Self::Catalog(_) | Self::RollCatalog(_) => return None,
        })
    }

    pub fn available(scope: ToolbarScope, query: &str) -> Vec<Self> {
        let mut actions: Vec<_> = LOCAL_ACTIONS
            .iter()
            .filter(|(_, target, label, _)| *target == scope && matches_query(label, query))
            .map(|(action, _, _, _)| *action)
            .collect();
        {
            for entry in catalog::search(query) {
                if entry.kind == EntryKind::Action
                    && (scope == ToolbarScope::Transport || entry.id.starts_with("action.midi."))
                    && matches!(entry.action, CatalogAction::Invoke(_))
                {
                    let action = if scope == ToolbarScope::PianoRoll {
                        Self::from_roll_catalog(entry.id)
                    } else {
                        Self::from_catalog(entry.id)
                    };
                    if !actions.contains(&action) {
                        actions.push(action);
                    }
                }
            }
        }
        // Keep Export visible when opening the picker, even before typing a filter.
        actions.sort_by_key(|action| match action {
            Self::Catalog("action.export") => 0,
            Self::Catalog("action.export.settings") => 1,
            _ => 2,
        });
        actions
    }

    pub fn scope(self) -> ToolbarScope {
        match self {
            Self::RollCatalog(_) => ToolbarScope::PianoRoll,
            Self::Catalog(_) => ToolbarScope::Transport,
            _ => self.metadata().1,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Catalog(id) | Self::RollCatalog(id) => {
                catalog::find(id).map_or("Action unavailable", |entry| entry.name)
            }
            _ => self.metadata().2,
        }
    }
    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Catalog(id) | Self::RollCatalog(id) => match id {
                "action.fx.parallel" => "Chain",
                "action.track.group" => "Group",
                "action.track.tuner" => "Tuner",
                "action.export" => "Export",
                "action.export.settings" => "Export Opts",
                "action.play" => "Play",
                "action.stop" => "Stop",
                "action.pattern" => "Pattern",
                "action.arrangement" => "Arrange",
                "action.mixer" => "Mixer",
                "action.reload" => "Reload",
                "action.clip.materialize" => "Materialize",
                "action.clip.split" => "Split",
                "action.clip.restore_trim" => "Restore",
                "action.clip.lock" => "Lock",
                "action.clip.gain.down" => "Clip −3dB",
                "action.clip.gain.up" => "Clip +3dB",
                "action.clip.gain.reset" => "Clip 0dB",
                "action.clip.gain" => "Gain",
                "action.clip.rename" => "Rename",
                "action.clip.color" => "Color",
                "action.clip.track.previous" => "Track ↑",
                "action.clip.track.next" => "Track ↓",
                "action.clip.delete" => "Delete",
                _ => self.label(),
            },
            _ => self.metadata().3,
        }
    }
    fn metadata(self) -> &'static (Self, ToolbarScope, &'static str, &'static str) {
        LOCAL_ACTIONS
            .iter()
            .find(|(action, _, _, _)| *action == self)
            .expect("registered local action")
    }
}

fn matches_query(label: &str, query: &str) -> bool {
    let normalize = |s: &str| {
        s.to_lowercase()
            .replace('á', "a")
            .replace('é', "e")
            .replace('í', "i")
            .replace('ó', "o")
            .replace('ú', "u")
    };
    normalize(label).contains(&normalize(query.trim()))
}
