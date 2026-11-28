//! Slots locales de distribución de vista (`A | B | C`) persistidos en `~/.jaybu.profile`.
//! Permiten guardar y recuperar en 1 clic el acomodo exacto de paneles, lados y proporciones.
use super::{CenterView, DawApp, pattern_editor::DrumViewMode, profile, workspace_focus::Panel};

pub(in crate::ui) const SLOT_LABELS: [&str; 3] = ["A", "B", "C"];
const PROFILE_KEYS: [&str; 3] = ["WORKSPACE_SLOT_A", "WORKSPACE_SLOT_B", "WORKSPACE_SLOT_C"];

#[derive(Clone, Debug, PartialEq)]
pub(in crate::ui) struct WorkspaceSlot {
    pub center_view: CenterView,
    pub drum_mode: DrumViewMode,
    pub explorer_width: f32,
    pub explorer_right: bool,
    pub fx_width: f32,
    pub fx_right: bool,
    pub drum_ratio: f32,
    pub drum_on_right: bool,
    pub vertical_ratio: f32,
    pub piano_roll_open: bool,
    pub utility_open: bool,
    pub lfo_open: bool,
    pub automation_mode: bool,
    pub expanded: Option<Panel>,
    pub custom: bool,
}

impl WorkspaceSlot {
    pub fn default_for(slot: usize) -> Self {
        match slot {
            // A: Producción (Arrangement + Explorador)
            0 => Self {
                center_view: CenterView::Arrangement,
                drum_mode: DrumViewMode::Steps,
                explorer_width: 240.0,
                explorer_right: false,
                fx_width: 0.0,
                fx_right: false,
                drum_ratio: 0.50,
                drum_on_right: false,
                vertical_ratio: 0.42,
                piano_roll_open: false,
                utility_open: false,
                lfo_open: false,
                automation_mode: false,
                expanded: None,
                custom: false,
            },
            // B: Beats / Pads (Drums MPC + Arrangement)
            1 => Self {
                center_view: CenterView::Session,
                drum_mode: DrumViewMode::Pads,
                explorer_width: 0.0,
                explorer_right: false,
                fx_width: 0.0,
                fx_right: true,
                drum_ratio: 0.50,
                drum_on_right: false,
                vertical_ratio: 0.42,
                piano_roll_open: false,
                utility_open: false,
                lfo_open: false,
                automation_mode: false,
                expanded: None,
                custom: false,
            },
            // C: Mezcla y FX (Mixer + Track FX a la derecha + Utility)
            _ => Self {
                center_view: CenterView::Mixer,
                drum_mode: DrumViewMode::Steps,
                explorer_width: 0.0,
                explorer_right: false,
                fx_width: 290.0,
                fx_right: true,
                drum_ratio: 0.50,
                drum_on_right: false,
                vertical_ratio: 0.34,
                piano_roll_open: false,
                utility_open: true,
                lfo_open: false,
                automation_mode: false,
                expanded: None,
                custom: false,
            },
        }
    }

    pub fn encode(&self) -> String {
        let view = match self.center_view {
            CenterView::Arrangement => "arr",
            CenterView::Session => "drums",
            CenterView::Mixer => "mixer",
        };
        let dm = match self.drum_mode {
            DrumViewMode::Steps => "steps",
            DrumViewMode::Pads => "pads",
        };
        let ex = match self.expanded {
            None => "none",
            Some(Panel::Arrangement) => "arr",
            Some(Panel::Center) => "center",
            Some(Panel::PianoRoll) => "roll",
            Some(Panel::Instrument) => "inst",
            Some(Panel::Fx) => "fx",
            Some(Panel::Explorer) => "exp",
        };
        let b = |flag: bool| if flag { 1 } else { 0 };
        format!(
            "v={view};dm={dm};ew={:.0};er={};fw={:.0};fr={};dr={:.3};dor={};vr={:.3};pr={};ut={};lfo={};au={};ex={ex}",
            self.explorer_width.clamp(0.0, 700.0),
            b(self.explorer_right),
            self.fx_width.clamp(0.0, 700.0),
            b(self.fx_right),
            self.drum_ratio.clamp(0.18, 0.88),
            b(self.drum_on_right),
            self.vertical_ratio.clamp(0.15, 0.85),
            b(self.piano_roll_open),
            b(self.utility_open),
            b(self.lfo_open),
            b(self.automation_mode),
        )
    }

    pub fn decode(raw: &str, fallback_slot: usize) -> Self {
        let mut out = Self::default_for(fallback_slot);
        let mut parsed_any = false;
        for part in raw.split(';') {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            let k = k.trim();
            let v = v.trim();
            parsed_any = true;
            match k {
                "v" => {
                    out.center_view = match v {
                        "drums" => CenterView::Session,
                        "mixer" => CenterView::Mixer,
                        _ => CenterView::Arrangement,
                    };
                }
                "dm" => {
                    out.drum_mode = if v == "pads" {
                        DrumViewMode::Pads
                    } else {
                        DrumViewMode::Steps
                    };
                }
                "ew" => {
                    if let Ok(n) = v.parse::<f32>()
                        && n.is_finite()
                    {
                        out.explorer_width = n.clamp(0.0, 700.0);
                    }
                }
                "er" => out.explorer_right = v == "1",
                "fw" => {
                    if let Ok(n) = v.parse::<f32>()
                        && n.is_finite()
                    {
                        out.fx_width = n.clamp(0.0, 700.0);
                    }
                }
                "fr" => out.fx_right = v == "1",
                "dr" => {
                    if let Ok(n) = v.parse::<f32>()
                        && n.is_finite()
                    {
                        out.drum_ratio = n.clamp(0.18, 0.88);
                    }
                }
                "dor" => out.drum_on_right = v == "1",
                "vr" => {
                    if let Ok(n) = v.parse::<f32>()
                        && n.is_finite()
                    {
                        out.vertical_ratio = n.clamp(0.15, 0.85);
                    }
                }
                "pr" => out.piano_roll_open = v == "1",
                "ut" => out.utility_open = v == "1",
                "lfo" => out.lfo_open = v == "1",
                "au" => out.automation_mode = v == "1",
                "ex" => {
                    out.expanded = match v {
                        "arr" => Some(Panel::Arrangement),
                        "center" => Some(Panel::Center),
                        "roll" => Some(Panel::PianoRoll),
                        "inst" => Some(Panel::Instrument),
                        "fx" => Some(Panel::Fx),
                        "exp" => Some(Panel::Explorer),
                        _ => None,
                    };
                }
                _ => {}
            }
        }
        out.custom = parsed_any;
        out
    }
}

pub(in crate::ui) struct WorkspacePresets {
    pub slots: [WorkspaceSlot; 3],
    pub active: Option<usize>,
    pub explorer_right: bool,
    pub fx_right: bool,
    pub drum_on_right: bool,
}

impl WorkspacePresets {
    pub fn load() -> Self {
        let mut slots = [
            WorkspaceSlot::default_for(0),
            WorkspaceSlot::default_for(1),
            WorkspaceSlot::default_for(2),
        ];
        if let Ok(content) = profile::load() {
            for line in content.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((key, val)) = line.split_once('=') else {
                    continue;
                };
                let key = key.trim();
                let val = val.trim().trim_matches('"').trim_matches('\'');
                for (idx, profile_key) in PROFILE_KEYS.iter().enumerate() {
                    if key == *profile_key && !val.is_empty() {
                        slots[idx] = WorkspaceSlot::decode(val, idx);
                    }
                }
            }
        }
        Self {
            slots,
            active: None,
            explorer_right: false,
            fx_right: false,
            drum_on_right: false,
        }
    }
}

impl DawApp {
    pub(in crate::ui) fn capture_workspace_slot(&self) -> WorkspaceSlot {
        WorkspaceSlot {
            center_view: self.center_view,
            drum_mode: self.pattern_editor.view_mode,
            explorer_width: self.explorer.width,
            explorer_right: self.workspace_presets.explorer_right,
            fx_width: self.fx.width,
            fx_right: self.workspace_presets.fx_right,
            drum_ratio: self.pattern_editor.workspace_ratio.unwrap_or(0.50),
            drum_on_right: self.workspace_presets.drum_on_right,
            vertical_ratio: self.workspace_split_ratio,
            piano_roll_open: self.piano_roll.open,
            utility_open: self.utility_open,
            lfo_open: self.lfo_ui.open,
            automation_mode: self.timeline.automation_mode,
            expanded: self.workspace_focus.expanded,
            custom: true,
        }
    }

    pub(in crate::ui) fn save_workspace_slot(&mut self, slot: usize) {
        let slot = slot.min(2);
        let captured = self.capture_workspace_slot();
        let encoded = captured.encode();
        self.workspace_presets.slots[slot] = captured;
        self.workspace_presets.active = Some(slot);
        let label = SLOT_LABELS[slot];
        match profile::save_values(&[(PROFILE_KEYS[slot], encoded)]) {
            Ok(()) => {
                self.status_message = format!("💾 Vista {label} guardada en tu perfil local");
            }
            Err(error) => {
                self.status_message = format!("Vista {label} guardada en sesión ({error})");
            }
        }
    }

    pub(in crate::ui) fn apply_workspace_slot(&mut self, slot: usize) {
        let slot = slot.min(2);
        let preset = self.workspace_presets.slots[slot].clone();
        self.workspace_presets.active = Some(slot);
        self.workspace_presets.explorer_right = preset.explorer_right;
        self.workspace_presets.fx_right = preset.fx_right;
        self.workspace_presets.drum_on_right = preset.drum_on_right;

        self.set_center_view(preset.center_view);
        self.pattern_editor.view_mode = preset.drum_mode;
        self.pattern_editor.workspace_ratio = Some(preset.drum_ratio.clamp(0.18, 0.88));
        self.workspace_split_ratio = preset.vertical_ratio.clamp(0.15, 0.85);

        self.resize_explorer(preset.explorer_width, 1600.0);
        self.resize_fx(preset.fx_width);

        self.piano_roll.open = preset.piano_roll_open && self.timeline.midi_clip.is_some();
        self.utility_open = preset.utility_open;
        self.lfo_ui.open = preset.lfo_open;
        self.timeline.automation_mode = preset.automation_mode;
        self.workspace_focus.expanded = preset.expanded;
        self.validate_workspace_focus();
        self.sync_midi_focus();

        let label = SLOT_LABELS[slot];
        let tag = if preset.custom {
            "guardada"
        } else {
            match slot {
                0 => "Producción",
                1 => "Beats / Pads",
                _ => "Mezcla / FX",
            }
        };
        self.status_message = format!("Vista {label} ({tag}) activada");
    }

    /// Invierte el lado izquierdo/derecho del panel principal o del Explorador (`⇄`).
    pub(in crate::ui) fn flip_workspace_side(&mut self, flip_explorer: bool) {
        if flip_explorer {
            self.workspace_presets.explorer_right = !self.workspace_presets.explorer_right;
            let side = if self.workspace_presets.explorer_right {
                "derecha"
            } else {
                "izquierda"
            };
            self.status_message = format!("⇄ Explorador movido a la {side}");
        } else if self.center_view == CenterView::Session {
            self.workspace_presets.drum_on_right = !self.workspace_presets.drum_on_right;
            let side = if self.workspace_presets.drum_on_right {
                "derecha"
            } else {
                "izquierda"
            };
            self.status_message = format!("⇄ Drums movido a la {side}");
        } else {
            self.workspace_presets.fx_right = !self.workspace_presets.fx_right;
            let side = if self.workspace_presets.fx_right {
                "derecha"
            } else {
                "izquierda"
            };
            self.status_message = format!("⇄ Track FX movido a la {side}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_slot_roundtrips_all_flags_and_ratios() {
        let slot = WorkspaceSlot {
            center_view: CenterView::Session,
            drum_mode: DrumViewMode::Pads,
            explorer_width: 260.0,
            explorer_right: true,
            fx_width: 310.0,
            fx_right: true,
            drum_ratio: 0.68,
            drum_on_right: true,
            vertical_ratio: 0.44,
            piano_roll_open: true,
            utility_open: true,
            lfo_open: true,
            automation_mode: true,
            expanded: Some(Panel::Center),
            custom: true,
        };
        let encoded = slot.encode();
        let decoded = WorkspaceSlot::decode(&encoded, 0);
        assert_eq!(decoded, slot);
    }
}
