//! Hay Synth UI controller (Stage + Voice Lab + Mod Matrix, JSON presets, and audio).
use crate::{
    instruments::synth::{SYNTH_ID, Synth},
    ui::DawApp,
};
use elevate::devices::{
    lab440,
    synth::{choir, guitar},
};
use elevate::{
    devices::{
        serum_import,
        synth::{
            EnvelopeMode, FACTORY_PRESETS, MATRIX_SLOTS, ModSource, ModTarget, RoomKind,
            SynthEngineKind, SynthParams, VoiceParams, cc, param, vital_factory_presets,
        },
        vital_import::{self, VitalPresetEntry},
    },
    musical::{
        midi::MidiMessage,
        model::InstrumentId,
        track::{TrackEdit, TrackKind},
    },
};
use gpui::{Bounds, Context, PathPromptOptions, Pixels, Point, ScrollHandle, Task};
use std::{cell::Cell, path::PathBuf, rc::Rc};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum SynthTab {
    #[default]
    Voice,
    Matrix,
    Stage,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum PresetSource {
    #[default]
    HayNative,
    ExternalVital,
    SerumFxp,
    User,
    Components,
}

impl PresetSource {
    pub const ALL: [Self; 5] = [
        Self::HayNative,
        Self::ExternalVital,
        Self::SerumFxp,
        Self::User,
        Self::Components,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::HayNative => "Vitalis",
            Self::ExternalVital => "Banks (.vital)",
            Self::SerumFxp => "Serum (.fxp)",
            Self::User => "User",
            Self::Components => "FX Effects",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::ui) enum PresetCategory {
    #[default]
    All,
    Bass,
    Lead,
    Pluck,
    Bell,
    Brass,
    Pad,
    Keys,
    Vocal,
    FxSeq,
    Texture,
}

impl PresetCategory {
    pub const ALL: [Self; 11] = [
        Self::All,
        Self::Bass,
        Self::Lead,
        Self::Pluck,
        Self::Bell,
        Self::Brass,
        Self::Pad,
        Self::Keys,
        Self::Vocal,
        Self::FxSeq,
        Self::Texture,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Bass => "Bass",
            Self::Lead => "Lead",
            Self::Pluck => "Pluck",
            Self::Bell => "Bell",
            Self::Brass => "Brass",
            Self::Pad => "Pad",
            Self::Keys => "Keys",
            Self::Vocal => "Vocal",
            Self::FxSeq => "FX / Seq",
            Self::Texture => "Texture",
        }
    }

    pub fn matches(self, name: &str, raw_cat: &str) -> bool {
        match self {
            Self::All => true,
            _ => classify_preset_category(name, raw_cat) == self,
        }
    }
}

pub(in crate::ui) fn classify_preset_category(name: &str, raw_cat: &str) -> PresetCategory {
    let cat = raw_cat.to_ascii_lowercase();
    let low = name.to_ascii_lowercase();
    let upper = name.to_uppercase();

    // Respect explicit native preset categories before keyword sniffing.
    if cat.contains("bell") {
        return PresetCategory::Bell;
    } else if cat.contains("brass") {
        return PresetCategory::Brass;
    } else if cat.contains("bass") {
        return PresetCategory::Bass;
    } else if cat.contains("lead") {
        return PresetCategory::Lead;
    } else if cat.contains("pluck") {
        return PresetCategory::Pluck;
    } else if cat.contains("pad") {
        return PresetCategory::Pad;
    } else if cat.contains("key") {
        return PresetCategory::Keys;
    } else if cat.contains("vocal") {
        return PresetCategory::Vocal;
    } else if cat.contains("fx") || cat.contains("seq") {
        return PresetCategory::FxSeq;
    } else if cat.contains("texture") {
        return PresetCategory::Texture;
    }

    let text = format!("{cat} {low}");
    if text.contains("bell")
        || text.contains("chime")
        || text.contains("glock")
        || text.contains("celest")
        || upper.starts_with("BL ")
    {
        PresetCategory::Bell
    } else if text.contains("brass")
        || text.contains("horn")
        || text.contains("braaam")
        || text.contains("trumpet")
        || upper.starts_with("BR ")
    {
        PresetCategory::Brass
    } else if text.contains("bass")
        || text.contains("sub")
        || text.contains("808")
        || text.contains("reese")
        || upper.starts_with("BA ")
        || upper.starts_with("BS ")
        || upper.contains(" - BA ")
    {
        PresetCategory::Bass
    } else if text.contains("lead")
        || text.contains("acid")
        || upper.starts_with("LD ")
        || upper.contains(" - LD ")
    {
        PresetCategory::Lead
    } else if text.contains("pad")
        || text.contains("swell")
        || upper.starts_with("PD ")
        || upper.contains(" - PD ")
    {
        PresetCategory::Pad
    } else if text.contains("key")
        || text.contains("piano")
        || text.contains("organ")
        || text.contains("rhodes")
        || upper.starts_with("KY ")
    {
        PresetCategory::Keys
    } else if text.contains("pluck")
        || text.contains("harp")
        || text.contains("guitar")
        || text.contains("mallet")
        || text.contains("kalimba")
        || text.contains("marimba")
        || upper.starts_with("PL ")
    {
        PresetCategory::Pluck
    } else if text.contains("vocal") || text.contains("choir") || text.contains("vox") {
        PresetCategory::Vocal
    } else if text.contains("seq")
        || text.contains("arp")
        || text.contains("sfx")
        || text.contains("fx")
        || text.contains("riser")
    {
        PresetCategory::FxSeq
    } else {
        PresetCategory::Texture
    }
}

#[derive(Clone)]
pub(in crate::ui) struct SynthPresetEntry {
    pub name: String,
    pub category: String,
    pub params: SynthParams,
}

#[derive(Clone, Copy)]
pub(in crate::ui) struct SynthKnobDrag {
    pub param_id: u16,
    pub origin_y: Pixels,
    pub start_val: f32,
    pub min: f32,
    pub max: f32,
}

pub(in crate::ui) use super::lab_controls::{LabPreview, LabTab};
#[derive(Default)]
pub(super) struct SynthUi {
    pub guitar: super::guitar::Panel,
    pub lab_tab: LabTab,
    pub lab_browser: crate::ui::views::lab_pages::Browser,
    pub bank_hide_scope: bool,
    pub bank_hide_keyboard: bool,
    pub lab_patchbay: crate::ui::views::lab440_cables::Patchbay,
    pub lab_preview: LabPreview,
    pub lab_group: usize,
    pub lab_board: usize,
    pub tab: SynthTab,
    pub preset_menu_open: bool,
    pub preset_source: PresetSource,
    pub preset_category: PresetCategory,
    pub preset_query: String,
    pub preset_search_focused: bool,
    pub preset_scroll: ScrollHandle,
    pub category_scroll: ScrollHandle,
    /// Vertical slider/knob drag (`u16` from `param::*` namespace).
    pub knob_drag: Option<SynthKnobDrag>,
    /// Direct interactive canvas drag (ADSR envelope, filter curve, wavetable, mod depth).
    pub canvas_drag: Option<super::synth_mods::SynthCanvasDrag>,
    /// Active drag on the XY pad (Space × Tone).
    pub stage_drag: bool,
    /// On-screen bounds of the XY pad and interactive envelope canvas.
    pub stage_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub env_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Active envelope and LFO tabs in the Vital Voice rack.
    pub selected_env: usize,
    pub selected_lfo: usize,
    /// Armed modulation source clicked to map onto the next clicked knob.
    pub armed_mod_source: Option<ModSource>,
    /// Inline right-click modulation menu opened for a specific knob.
    pub knob_mod_menu: Option<super::synth_mods::KnobModMenu>,
    /// Matrix preset browser category, route-only toggle, and active preset id.
    pub matrix_category: super::synth_matrix_presets::MatrixPresetCategory,
    pub matrix_routes_only: bool,
    pub active_matrix_preset: Option<&'static str>,
    /// User-saved presets in `~/.local/share/jap-studio/presets/synth/`.
    pub user_presets: Vec<SynthPresetEntry>,
    pub user_presets_loaded: bool,
    /// `.vital` presets discovered in `~/.local/share/vital`, `~/library`, and mounted drives.
    pub vital_library: Vec<VitalPresetEntry>,
    pub vital_library_loaded: bool,
    pub vital_index: Option<usize>,
    pub vital_picker: Option<Task<()>>,
    /// Live visual telemetry (oscilloscope, transient trail, L/R meter, and ADSR/LFO phase).
    pub scope_scratch: Vec<[f32; 2]>,
    pub scope_wave: Vec<f32>,
    pub transient_trail: Vec<f32>,
    pub meter_l: f32,
    pub meter_r: f32,
    pub transient_peak: f32,
    pub note_started_at: Option<std::time::Instant>,
    pub note_released_at: Option<std::time::Instant>,
    pub lfo_epoch: [Option<std::time::Instant>; 2],
}

impl SynthUi {
    pub fn dragging(&self) -> bool {
        self.knob_drag.is_some() || self.stage_drag || self.canvas_drag.is_some()
    }

    pub fn scope_active(&self) -> bool {
        self.meter_l > 0.0025
            || self.meter_r > 0.0025
            || self.transient_peak > 0.0025
            || self
                .note_released_at
                .is_some_and(|t| t.elapsed().as_secs_f32() < 1.8)
    }

    pub fn ingest_scope(&mut self, samples: &[[f32; 2]]) {
        const WAVE_PTS: usize = 128;
        const TRAIL_BARS: usize = 56;
        if self.scope_wave.len() != WAVE_PTS {
            self.scope_wave.resize(WAVE_PTS, 0.0);
        }
        if self.transient_trail.len() != TRAIL_BARS {
            self.transient_trail.resize(TRAIL_BARS, 0.0);
        }
        if samples.is_empty() {
            // Smooth decay when no new blocks arrive during the frame.
            self.meter_l *= 0.86;
            self.meter_r *= 0.86;
            self.transient_peak *= 0.90;
            for w in &mut self.scope_wave {
                *w *= 0.82;
            }
            if self.transient_peak > 0.001
                || self.transient_trail.last().copied().unwrap_or(0.0) > 0.002
            {
                self.transient_trail.remove(0);
                self.transient_trail.push(self.meter_l.max(self.meter_r));
            }
            return;
        }
        let mut pk_l = 0.0_f32;
        let mut pk_r = 0.0_f32;
        for &[l, r] in samples {
            pk_l = pk_l.max(l.abs());
            pk_r = pk_r.max(r.abs());
        }
        self.meter_l = pk_l.max(self.meter_l * 0.78).min(1.0);
        self.meter_r = pk_r.max(self.meter_r * 0.78).min(1.0);
        let blk_peak = pk_l.max(pk_r).min(1.0);
        self.transient_peak = blk_peak.max(self.transient_peak * 0.88);

        // Shift real-time transient history (left = past, right = present).
        self.transient_trail.remove(0);
        self.transient_trail.push(blk_peak);

        // Rising zero-crossing triggered oscilloscope for a crisp, stable waveform.
        let need = WAVE_PTS * 2;
        let mut trig = 0usize;
        if samples.len() > need {
            let search_end = samples.len() - need;
            for i in 1..search_end {
                let prev = 0.5 * (samples[i - 1][0] + samples[i - 1][1]);
                let cur = 0.5 * (samples[i][0] + samples[i][1]);
                if prev <= 0.0 && cur > 0.0 {
                    trig = i;
                    break;
                }
            }
        }
        let avail = samples.len().saturating_sub(trig);
        let stride = (avail / WAVE_PTS).max(1);
        for i in 0..WAVE_PTS {
            let idx = (trig + i * stride).min(samples.len() - 1);
            let mono = 0.5 * (samples[idx][0] + samples[idx][1]);
            self.scope_wave[i] = mono.clamp(-1.0, 1.0);
        }
    }

    pub fn ensure_user_presets_loaded(&mut self) {
        if !self.user_presets_loaded {
            self.user_presets_loaded = true;
            self.user_presets = load_user_presets();
        }
    }
    pub fn ensure_external_bank(&mut self) {
        if !self.vital_library_loaded {
            self.vital_library_loaded = true;
            self.vital_library = vital_import::discover_vital_presets();
        }
    }

    pub fn presets_for(&self, lab: bool) -> Vec<SynthPresetEntry> {
        let mut list = if lab {
            lab440::NAMES
                .iter()
                .enumerate()
                .map(|(i, name)| SynthPresetEntry {
                    name: (*name).to_owned(),
                    category: lab440::category(i).into(),
                    params: lab440::preset(i),
                })
                .collect()
        } else {
            let mut list: Vec<SynthPresetEntry> = FACTORY_PRESETS
                .iter()
                .map(|p| SynthPresetEntry {
                    name: p.name.to_owned(),
                    category: p.category.to_owned(),
                    params: p.to_params(),
                })
                .collect();
            for (name, cat, params) in vital_factory_presets() {
                list.push(SynthPresetEntry {
                    name: name.to_owned(),
                    category: cat.to_owned(),
                    params,
                });
            }
            list
        };
        list.extend(
            self.user_presets
                .iter()
                .filter(|p| {
                    !matches!(
                        p.params.engine,
                        SynthEngineKind::Guitar | SynthEngineKind::Choir
                    ) && (p.params.engine == SynthEngineKind::Lab440) == lab
                })
                .cloned(),
        );
        list
    }
}

fn user_presets_dir() -> Option<PathBuf> {
    dirs::data_local_dir().map(|d| d.join("jap-studio").join("presets").join("synth"))
}

fn load_user_presets() -> Vec<SynthPresetEntry> {
    let Some(dir) = user_presets_dir() else {
        return Vec::new();
    };
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let name = val
            .get("preset_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| {
                path.file_stem()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned()
            });
        let read_f = |k: &str, d: f32| {
            val.get(k)
                .and_then(|v| v.as_f64())
                .map(|v| (v as f32).clamp(0.0, 1.0))
                .unwrap_or(d)
        };
        let engine =
            SynthEngineKind::from_u8(val.get("engine").and_then(|v| v.as_u64()).unwrap_or(1) as u8);
        let room = RoomKind::from_u8(val.get("room").and_then(|v| v.as_u64()).unwrap_or(1) as u8);
        let mode =
            EnvelopeMode::from_u8(val.get("mode").and_then(|v| v.as_u64()).unwrap_or(1) as u8);
        let mut params = SynthParams {
            engine,
            room,
            distance: read_f("distance", 0.25),
            shape: read_f("shape", 0.45),
            tone: read_f("tone", 0.55),
            body: read_f("body", 0.55),
            motion: read_f("motion", 0.30),
            mode,
            time: read_f("time", 0.50),
            touch: read_f("touch", 0.55),
            glide: read_f("glide", 0.0),
            gain: read_f("gain", 0.80),
            preset_name: name.clone(),
            voice: VoiceParams::default(),
            custom_wt_a: None,
            lab: elevate::devices::lab440::LabPatch::default().normalized(),
            custom_wt_b: None,
        };
        if let Some(voice_map) = val.get("voice_params").and_then(|v| v.as_object()) {
            for (k, v) in voice_map {
                if let (Ok(pid), Some(f)) = (k.parse::<u16>(), v.as_f64()) {
                    params.set_param(pid, f as f32);
                }
            }
        }
        params.clamp_all();
        entries.push(SynthPresetEntry {
            name,
            category: "User".into(),
            params,
        });
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}

impl DawApp {
    pub(in crate::ui) fn is_synth_id(&self, id: InstrumentId) -> bool {
        id == self.active_synth_id || self.synth_instances.contains_key(&id)
    }

    pub(in crate::ui) fn synth_selected(&self) -> bool {
        self.tracks
            .get(self.cursor_row)
            .and_then(|t| t.instrument)
            .is_some_and(|id| self.is_synth_id(id))
    }

    pub(in crate::ui) fn activate_synth(&mut self, id: InstrumentId) {
        if self.is_choir(id) {
            self.synth_ui.ensure_user_presets_loaded();
        }
        if id == self.active_synth_id {
            return;
        }
        let Some(next) = self.synth_instances.remove(&id) else {
            return;
        };
        self.stop_guitar_preview();
        self.cancel_lab_preview();
        let previous = std::mem::replace(&mut self.synth, next);
        self.synth_instances.insert(self.active_synth_id, previous);
        self.active_synth_id = id;
        self.reset_synth_browser();
    }

    fn reset_synth_browser(&mut self) {
        self.finish_synth_drag();
        self.synth_ui.armed_mod_source = None;
        self.synth_ui.preset_menu_open = false;
        self.synth_ui.preset_search_focused = false;
        self.synth_ui.preset_source = PresetSource::HayNative;
        self.synth_ui.preset_category = PresetCategory::All;
        self.synth_ui.preset_query.clear();
        self.synth_ui.preset_scroll.scroll_to_item(0);
        self.synth_ui.vital_index = None;
        self.synth_ui.knob_mod_menu = None;
        self.synth_ui.armed_mod_source = None;
        self.synth_ui.lab_tab = LabTab::Panel;
        self.synth_ui.lab_patchbay = Default::default();
        self.synth_ui.lab_preview = Default::default();
        self.synth_ui.lab_board = lab440::LabPatch::from_params(&self.synth.params)
            .layers()
            .iter()
            .position(|osc| osc.level != 0.)
            .map_or(0, |i| i + 1);
    }

    pub(in crate::ui) fn synth_family(&self, id: InstrumentId) -> &'static str {
        if self.is_guitar(id) {
            "Hay Guitar"
        } else if self.is_choir(id) {
            "Hay Choir"
        } else if self.is_lab440(id) {
            "Lab 440"
        } else {
            "Vitalis"
        }
    }
    pub(in crate::ui) fn is_guitar(&self, id: InstrumentId) -> bool {
        if id == self.active_synth_id {
            self.synth.params.engine == SynthEngineKind::Guitar
        } else {
            self.synth_instances
                .get(&id)
                .is_some_and(|s| s.params.engine == SynthEngineKind::Guitar)
        }
    }
    fn is_choir(&self, id: InstrumentId) -> bool {
        if id == self.active_synth_id {
            self.synth.params.engine == SynthEngineKind::Choir
        } else {
            self.synth_instances
                .get(&id)
                .is_some_and(|s| s.params.engine == SynthEngineKind::Choir)
        }
    }
    pub(in crate::ui) fn is_lab440(&self, id: InstrumentId) -> bool {
        if id == self.active_synth_id {
            self.synth.params.engine == SynthEngineKind::Lab440
        } else {
            self.synth_instances
                .get(&id)
                .is_some_and(|s| s.params.engine == SynthEngineKind::Lab440)
        }
    }

    pub(in crate::ui) fn synth_track(&self) -> Option<usize> {
        self.tracks
            .iter()
            .position(|t| t.instrument == Some(self.active_synth_id))
    }

    pub(in crate::ui) fn synth_snapshot(&self, id: InstrumentId) -> SynthParams {
        let mut patch = self.live_synth_snapshot(id);
        if id == self.active_synth_id && patch.engine == SynthEngineKind::Lab440 {
            patch.lab = self.synth_ui.lab_preview.original(patch.lab);
        }
        patch
    }

    pub(in crate::ui) fn live_synth_snapshot(&self, id: InstrumentId) -> SynthParams {
        if id == self.active_synth_id {
            self.synth.snapshot()
        } else {
            self.synth_instances
                .get(&id)
                .map(|s| s.snapshot())
                .unwrap_or_default()
        }
    }

    pub(in crate::ui) fn synth_automation_params(
        &self,
        id: InstrumentId,
    ) -> impl Iterator<Item = &'static elevate::devices::synth::SynthParamSpec> + use<> {
        let params = if id == self.active_synth_id {
            Some(&self.synth.params)
        } else {
            self.synth_instances.get(&id).map(|s| &s.params)
        };
        let circuit = params.is_some_and(|p| p.engine == SynthEngineKind::Lab440);
        let independent =
            circuit && params.is_some_and(|p| p.get_param(lab440::variation::MODE) >= 0.75);
        let physical = circuit && params.is_some_and(|p| p.get_param(lab440::FILTER_MODEL) >= 0.25);
        let physical_b =
            circuit && params.is_some_and(|p| p.get_param(lab440::B_FILTER_MODEL) >= 0.25);
        let lanes = if self.is_guitar(id) {
            guitar::LANES
        } else if self.is_choir(id) {
            choir::LANES
        } else {
            elevate::devices::synth::AUTOMATABLE_PARAMS
        };
        lanes.iter().filter(move |s| {
            matches!(s.id, param::TOUCH | param::GAIN | param::GLIDE)
                || match s.id {
                    lab440::variation::PITCH_SPREAD..=lab440::variation::LEVEL => independent,
                    lab440::VINTAGE => circuit && !independent,
                    lab440::FIRST..=lab440::IMPERFECTIONS => circuit,
                    lab440::FILTER_CAP..=lab440::RES_TIME => physical,
                    lab440::B_FILTER_CAP | lab440::B_TEMPERATURE => physical_b,
                    lab440::SECOND_LEVEL..=lab440::LAST
                    | lab440::FIRST_LEVEL..=lab440::BEND_RANGE
                    | lab440::SAW..=lab440::PARAM_END => circuit,
                    _ => !circuit,
                }
        })
    }

    pub(in crate::ui) fn synth_name(&self, id: InstrumentId) -> &str {
        if id == self.active_synth_id {
            self.synth.name()
        } else {
            self.synth_instances
                .get(&id)
                .map_or("Hay Synth", |s| s.name())
        }
    }

    pub(in crate::ui) fn insert_synth_track(&mut self) {
        self.edit_track_structure(TrackEdit::Insert);
        if let Some(track) = self.tracks.get_mut(self.cursor_row) {
            track.name = "Vitalis".into();
            track.kind = TrackKind::Synth;
            self.add_synth(self.cursor_row);
        }
    }

    pub(in crate::ui) fn add_lab440(&mut self, track: usize) {
        self.add_native_synth(track, SynthEngineKind::Lab440);
    }

    pub(in crate::ui) fn add_synth(&mut self, track: usize) {
        self.add_native_synth(track, SynthEngineKind::Analog);
    }

    pub(in crate::ui) fn add_guitar(&mut self, track: usize) {
        self.add_native_synth(track, SynthEngineKind::Guitar);
    }

    pub(in crate::ui) fn add_choir(&mut self, track: usize) {
        self.add_native_synth(track, SynthEngineKind::Choir);
    }

    fn add_native_synth(&mut self, mut track: usize, engine: SynthEngineKind) {
        let lab = engine == SynthEngineKind::Lab440;
        let choir = engine == SynthEngineKind::Choir;
        let guitar = engine == SynthEngineKind::Guitar;
        // Opening the other instrument must never overwrite a playing patch.
        if let Some(id) = self.tracks.get(track).and_then(|t| t.instrument)
            && self.is_synth_id(id)
            && (self.is_lab440(id) != lab
                || self.is_choir(id) != choir
                || self.is_guitar(id) != guitar)
        {
            let count = self.tracks.len();
            self.insert_audio_track_at_end();
            if self.tracks.len() <= count {
                return;
            }
            track = self.cursor_row;
        }
        if track >= self.tracks.len() {
            return;
        }
        if self.tracks[track].kind == TrackKind::Group {
            self.status_message = "Add Hay Synth to a child track of the Thread".into();
            return;
        }
        self.synth_ui.ensure_user_presets_loaded();
        if !lab && !choir && !guitar {
            self.synth_ui.ensure_external_bank();
        }
        let existing = self.tracks[track]
            .instrument
            .filter(|id| self.is_synth_id(*id));
        let id = existing.unwrap_or_else(|| {
            if self.tracks.iter().any(|t| t.instrument == Some(SYNTH_ID)) {
                InstrumentId::fresh()
            } else {
                SYNTH_ID
            }
        });
        if id != self.active_synth_id && !self.synth_instances.contains_key(&id) {
            let mut inst = Synth::default();
            inst.configure_audio(self.settings.audio.saved.clone());
            self.synth_instances.insert(id, inst);
        }
        self.tracks[track].instrument = Some(id);
        self.detach_non_drum_clip_targets();
        self.activate_synth(id);
        if existing.is_none() {
            self.reset_synth_browser();
            if guitar {
                self.install_synth_patch(guitar::preset());
            } else if choir {
                self.install_synth_patch(choir::preset(0));
            } else if lab
                || matches!(
                    self.synth.params.engine,
                    SynthEngineKind::Lab440 | SynthEngineKind::Choir | SynthEngineKind::Guitar
                )
            {
                self.install_synth_patch(if lab {
                    lab440::preset(lab440::MEDIANOCHE)
                } else {
                    SynthParams::init_clean()
                });
            }
            if self.tracks[track].name == "New Track" {
                self.tracks[track].name = self.synth_family(id).into();
            }
        }
        self.track_revision = self.track_revision.wrapping_add(1);
        self.cursor_row = track;
        self.open_track_instrument(self.tracks[track].id);
        self.sync_midi_focus();
        self.publish_track_fx();
        self.publish_routing_edit();
        self.status_message = format!(
            "{} · {} · M toggles MIDI keyboard",
            self.synth_family(id),
            self.synth.name().trim_start_matches("Lab 440 · ")
        );
    }

    pub(in crate::ui) fn synth_note_on(&mut self, note: u8, velocity: u8) {
        let Some(track) = self.synth_track() else {
            return;
        };
        let now = std::time::Instant::now();
        self.synth_ui.guitar.last = None;
        self.synth_ui.note_started_at = Some(now);
        self.synth_ui.note_released_at = None;
        self.start_lfo_preview(now);
        let id = self.active_synth_id;
        if self
            .player
            .as_ref()
            .is_some_and(|player| player.has_instrument(id))
        {
            if self.synth.note_on_shared(note, velocity) {
                let sent = self.player.as_ref().is_some_and(|player| {
                    player.send_live_midi(id, MidiMessage::NoteOn { note, velocity })
                });
                if sent {
                    self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
                } else {
                    self.synth.note_off_shared(note);
                    self.status_message = "Playback MIDI queue is full; play the note again".into();
                }
            }
            return;
        }
        if self.synth.held(note) || self.audio_feedback.has_silent_note(id, note) {
            return;
        }
        match self.synth.note_on(
            note,
            velocity,
            self.track_gain(track),
            self.utility.clone(),
            self.track_pan(track),
            self.track_fx_gain(track),
        ) {
            Ok(true) => {
                self.clear_audio_output_error();
                self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
            }
            Ok(false) => {}
            Err(e) => {
                self.report_audio_output_error(format!("Hay Synth: {e}"));
                self.audio_feedback.insert_silent_note(id, note);
                self.record_instrument_midi(id, MidiMessage::NoteOn { note, velocity });
            }
        }
    }

    pub(in crate::ui) fn synth_midi(&mut self, message: MidiMessage) {
        match message {
            MidiMessage::NoteOn { note, velocity } => self.synth_note_on(note, velocity),
            MidiMessage::NoteOff { note } => {
                self.audio_feedback
                    .take_silent_note(self.active_synth_id, note);
                if let Some(player) = &self.player
                    && player.has_instrument(self.active_synth_id)
                {
                    player.send_live_midi(self.active_synth_id, message);
                    self.synth.note_off_shared(note);
                } else {
                    self.synth.note_off(note);
                }
                if self.synth.active_note_count() == 0 {
                    self.synth_ui.note_released_at = Some(std::time::Instant::now());
                }
                self.record_instrument_midi(self.active_synth_id, message);
            }
            MidiMessage::AllNotesOff => {
                if let Some(player) = &self.player
                    && player.has_instrument(self.active_synth_id)
                {
                    player.send_live_midi(self.active_synth_id, message);
                }
                self.synth.all_notes_off();
            }
            MidiMessage::ControlChange { cc: c, value } => {
                if let Some(player) = &self.player
                    && player.has_instrument(self.active_synth_id)
                {
                    player.send_live_midi(self.active_synth_id, message);
                } else {
                    self.synth.midi(0xb0, c, value);
                }
            }
            MidiMessage::PitchBend { bend } => {
                if let Some(player) = &self.player
                    && player.has_instrument(self.active_synth_id)
                {
                    player.send_live_midi(self.active_synth_id, message);
                } else {
                    let value = (bend as i32 + 8192).clamp(0, 16383) as u16;
                    self.synth
                        .midi(0xe0, (value & 127) as u8, (value >> 7) as u8);
                }
            }
            MidiMessage::ProgramChange { program } => {
                self.apply_synth_preset_index(usize::from(program));
            }
        }
    }

    pub(in crate::ui) fn sync_synth_params_to_player(
        &self,
        id: InstrumentId,
        params: &SynthParams,
    ) {
        let Some(player) = &self.player else {
            return;
        };
        if !player.has_instrument(id) {
            return;
        }
        player.send_synth_wavetable(id, 0, params.custom_wt_a.clone());
        player.send_synth_wavetable(id, 1, params.custom_wt_b.clone());
        for (pid, value) in params.all_param_pairs() {
            player.send_synth_control(id, pid, value);
        }
    }

    pub(in crate::ui) fn push_all_synth_live(&mut self) {
        self.synth.update_live();
        self.sync_synth_params_to_player(self.active_synth_id, &self.synth.params);
    }

    /// Updates any `param::*` parameter (Stage, Voice Lab, or Mod Matrix) live without blocking.
    pub(in crate::ui) fn set_synth_voice_param(&mut self, param_id: u16, value: f32) {
        if self.synth.params.engine == SynthEngineKind::Lab440 {
            if param_id == param::ENGINE {
                self.cancel_lab_preview();
            } else {
                self.prepare_lab_edit(param_id);
            }
        }
        self.write_synth_voice_param(param_id, value);
    }

    pub(in crate::ui) fn write_synth_voice_param(&mut self, param_id: u16, value: f32) {
        if matches!(
            param_id,
            param::ENV1_ATTACK | param::ENV1_DECAY | param::ENV1_SUSTAIN | param::ENV1_RELEASE
        ) && !self.synth.params.voice.env1_override
        {
            self.synth.params.set_param(param::ENV1_OVERRIDE, 1.0);
            self.synth
                .update_live_voice_param(param::ENV1_OVERRIDE, 1.0);
            if let Some(player) = &self.player
                && player.has_instrument(self.active_synth_id)
            {
                player.send_synth_control(self.active_synth_id, param::ENV1_OVERRIDE, 1.0);
            }
        }
        self.synth.params.set_param(param_id, value);
        let cleared_slot = if param_id == param::OSC_A_TABLE
            && self.synth.params.custom_wt_a.take().is_some()
        {
            self.synth.update_live_wavetable(0, None);
            Some(0u8)
        } else if param_id == param::OSC_B_TABLE && self.synth.params.custom_wt_b.take().is_some() {
            self.synth.update_live_wavetable(1, None);
            Some(1u8)
        } else {
            None
        };
        let clamped = self.synth.params.get_param(param_id);
        self.synth.update_live_voice_param(param_id, clamped);
        if let Some(player) = &self.player
            && player.has_instrument(self.active_synth_id)
        {
            if let Some(slot) = cleared_slot {
                player.send_synth_wavetable(self.active_synth_id, slot, None);
            }
            player.send_synth_control(self.active_synth_id, param_id, clamped);
        }
        self.track_revision = self.track_revision.wrapping_add(1);
    }

    pub(in crate::ui) fn set_synth_param(&mut self, cc_id: u8, raw_value: f32) {
        let param_id = match cc_id {
            cc::DISTANCE => param::DISTANCE,
            cc::SHAPE => param::SHAPE,
            cc::TONE => param::TONE,
            cc::BODY => param::BODY,
            cc::MOTION => param::MOTION,
            cc::TIME => param::TIME,
            cc::TOUCH => param::TOUCH,
            cc::GLIDE => param::GLIDE,
            cc::GAIN => param::GAIN,
            _ => return,
        };
        self.set_synth_voice_param(param_id, raw_value);
        let v = self.synth.params.get_param(param_id);
        let label = match cc_id {
            cc::DISTANCE => "Distance",
            cc::SHAPE => self.synth.params.engine.shape_hint(),
            cc::TONE => "Tone",
            cc::BODY => "Body",
            cc::MOTION => "Motion",
            cc::TIME => "Time",
            cc::TOUCH => "Touch",
            cc::GLIDE => "Glide",
            cc::GAIN => "Out",
            _ => "Param",
        };
        self.status_message = format!("Hay Synth · {label}: {:.0}%", v * 100.0);
    }

    pub(in crate::ui) fn set_synth_engine(&mut self, engine: SynthEngineKind) {
        self.set_synth_voice_param(param::ENGINE, engine as u8 as f32);
        self.status_message = format!(
            "Hay Synth · Engine: {} (Shape = {})",
            engine.label(),
            engine.shape_hint()
        );
    }

    pub(in crate::ui) fn set_synth_room(&mut self, room: RoomKind) {
        self.set_synth_voice_param(param::ROOM, room as u8 as f32);
        self.status_message = format!("Hay Synth · Room: {}", room.label());
    }

    pub(in crate::ui) fn set_synth_mode(&mut self, mode: EnvelopeMode) {
        self.set_synth_voice_param(param::ENV1_OVERRIDE, 0.0);
        self.set_synth_voice_param(param::MODE, mode as u8 as f32);
        self.status_message = format!("Hay Synth · Env1 Mode: {}", mode.label());
    }

    pub(in crate::ui) fn step_matrix_source(&mut self, slot: usize, delta: isize) {
        if slot >= MATRIX_SLOTS {
            return;
        }
        let cur = self.synth.params.voice.matrix[slot].source as u8 as isize;
        let len = ModSource::ALL.len() as isize;
        let next = (cur + delta).rem_euclid(len) as u8;
        self.set_synth_voice_param(param::matrix_source(slot), f32::from(next));
        if self.synth.params.voice.matrix[slot].amount.abs() < 0.01 && next != 0 {
            self.set_synth_voice_param(param::matrix_amount(slot), 0.35);
        }
        let s = self.synth.params.voice.matrix[slot].source.label();
        self.status_message = format!("Matrix #{} · Source: {s}", slot + 1);
    }

    pub(in crate::ui) fn step_matrix_target(&mut self, slot: usize, delta: isize) {
        if slot >= MATRIX_SLOTS {
            return;
        }
        let cur = self.synth.params.voice.matrix[slot].target as u8 as isize;
        let len = ModTarget::ALL.len() as isize;
        let next = (cur + delta).rem_euclid(len) as u8;
        self.set_synth_voice_param(param::matrix_target(slot), f32::from(next));
        if self.synth.params.voice.matrix[slot].amount.abs() < 0.01 && next != 0 {
            self.set_synth_voice_param(param::matrix_amount(slot), 0.35);
        }
        let t = self.synth.params.voice.matrix[slot].target.label();
        self.status_message = format!("Matrix #{} · Target: {t}", slot + 1);
    }

    pub(in crate::ui) fn clear_matrix_slot(&mut self, slot: usize) {
        if slot >= MATRIX_SLOTS {
            return;
        }
        self.set_synth_voice_param(param::matrix_source(slot), 0.0);
        self.set_synth_voice_param(param::matrix_target(slot), 0.0);
        self.set_synth_voice_param(param::matrix_amount(slot), 0.0);
        self.status_message = format!("Matrix #{} cleared", slot + 1);
    }

    pub(in crate::ui) fn current_synth_preset_index(&self) -> Option<usize> {
        let presets = self
            .synth_ui
            .presets_for(self.synth.params.engine == SynthEngineKind::Lab440);
        presets
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&self.synth.params.preset_name))
    }

    pub(in crate::ui) fn install_synth_patch(&mut self, next: SynthParams) {
        self.synth_ui.vital_index = None;
        self.synth_ui.preset_source = PresetSource::HayNative;
        self.synth_ui.active_matrix_preset = None;
        self.synth_ui.lab_patchbay = Default::default();
        self.synth_ui.lab_preview = Default::default();
        self.synth_ui.lab_board = lab440::LabPatch::from_params(&next)
            .layers()
            .iter()
            .position(|osc| osc.level != 0.)
            .map_or(0, |i| i + 1);
        if self.is_guitar(self.active_synth_id) != (next.engine == SynthEngineKind::Guitar) {
            self.stop_guitar_preview();
            self.synth.stop();
        }
        self.synth.params = next;
        self.push_all_synth_live();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.status_message = format!("Synth · {}", self.synth.params.preset_name);
    }
    pub(in crate::ui) fn apply_synth_preset_index(&mut self, index: usize) {
        // A hardware program change must not swap Guitar for a Vitalis patch.
        if self.is_guitar(self.active_synth_id) {
            if index < 2 {
                self.guitar_param(guitar::NYLON, index as f32);
            }
            return;
        }
        self.synth_ui.ensure_user_presets_loaded();
        let presets = self
            .synth_ui
            .presets_for(self.synth.params.engine == SynthEngineKind::Lab440);
        let Some(entry) = presets.get(index) else {
            return;
        };
        self.install_synth_patch(entry.params.clone());
        if entry.category == "User" && entry.params.engine == SynthEngineKind::Lab440 {
            self.synth_ui.preset_source = PresetSource::User;
        }
        self.status_message = format!(
            "{} · {}",
            self.synth_family(self.active_synth_id),
            entry.name.trim_start_matches("Lab 440 · ")
        );
    }

    pub(in crate::ui) fn bank_factory(&mut self, id: usize) {
        self.install_synth_patch(lab440::preset(id));
    }

    pub(in crate::ui) fn lab_copy(
        &self,
        key: &'static str,
        _english: &'static str,
    ) -> &'static str {
        self.tr(key)
    }

    pub(in crate::ui) fn step_synth_preset(&mut self, delta: isize) {
        if self.is_guitar(self.active_synth_id) {
            return;
        }
        self.synth_ui.ensure_user_presets_loaded();
        if self.synth.params.engine == SynthEngineKind::Choir {
            let current = choir::NAMES
                .iter()
                .position(|n| *n == self.synth.params.preset_name)
                .unwrap_or(0);
            self.install_synth_patch(choir::preset(
                (current as isize + delta).rem_euclid(choir::NAMES.len() as isize) as usize,
            ));
            return;
        }
        if self.synth.params.engine == SynthEngineKind::Lab440 && self.step_lab_bank(delta) {
            return;
        }
        // When using an external bank (.vital / .fxp), ◀ ▶ navigates within the same bank/filter.
        if self.synth.params.engine != SynthEngineKind::Lab440
            && (self.synth_ui.vital_index.is_some()
                || matches!(
                    self.synth_ui.preset_source,
                    PresetSource::ExternalVital | PresetSource::SerumFxp
                ))
        {
            if !self.synth_ui.vital_library.is_empty() {
                self.step_vital_preset(delta);
                return;
            }
        }
        let presets = self
            .synth_ui
            .presets_for(self.synth.params.engine == SynthEngineKind::Lab440);
        if presets.is_empty() {
            return;
        }
        let current = self.current_synth_preset_index().unwrap_or(0);
        let len = presets.len() as isize;
        let next = (current as isize + delta).rem_euclid(len) as usize;
        self.apply_synth_preset_index(next);
    }

    pub(in crate::ui) fn reset_synth_init(&mut self) {
        self.install_synth_patch(if self.is_guitar(self.active_synth_id) {
            guitar::preset()
        } else if self.synth.params.engine == SynthEngineKind::Choir {
            choir::preset(0)
        } else if self.synth.params.engine == SynthEngineKind::Lab440 {
            lab440::preset(0)
        } else {
            SynthParams::init_clean()
        });
    }

    pub(in crate::ui) fn add_synth_track_fx(&mut self, fx_id: &str) {
        let Some(track_idx) = self.synth_track() else {
            self.status_message = "Assign Hay Synth to a track to insert effects".into();
            return;
        };
        let track_id = self.tracks[track_idx].id;
        let target = crate::ui::fx::FxTarget {
            track: track_id,
            node: None,
        };
        let res = if self.lua_components.registry.contains_key(fx_id) {
            self.insert_lua_component(target, fx_id)
        } else {
            self.insert_fx(target, fx_id)
        };
        match res {
            Ok(()) => {
                self.show_fx();
                self.refresh_project_dirty();
            }
            Err(e) => self.status_message = format!("FX: {e}"),
        }
    }

    pub(in crate::ui) fn step_vital_preset(&mut self, delta: isize) {
        self.synth_ui.ensure_user_presets_loaded();
        self.synth_ui.ensure_external_bank();
        let want_ext = if self.synth_ui.preset_source == PresetSource::SerumFxp {
            Some("fxp")
        } else if self.synth_ui.preset_source == PresetSource::ExternalVital {
            Some("vital")
        } else {
            None
        };
        let cat = self.synth_ui.preset_category;
        let q = self.synth_ui.preset_query.trim().to_ascii_lowercase();
        let filtered: Vec<usize> = self
            .synth_ui
            .vital_library
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let ext_ok = want_ext.is_none_or(|ext| {
                    e.path
                        .extension()
                        .and_then(|x| x.to_str())
                        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
                });
                let cat_ok = cat.matches(&e.name, &e.pack);
                let q_ok = q.is_empty()
                    || e.name.to_ascii_lowercase().contains(&q)
                    || e.pack.to_ascii_lowercase().contains(&q);
                ext_ok && cat_ok && q_ok
            })
            .map(|(i, _)| i)
            .collect();
        let indices = if filtered.is_empty() {
            (0..self.synth_ui.vital_library.len()).collect::<Vec<_>>()
        } else {
            filtered
        };
        if indices.is_empty() {
            self.status_message =
                "No .vital presets found in library · use \"Import .vital\"".into();
            return;
        }
        let pos = self
            .synth_ui
            .vital_index
            .and_then(|cur| indices.iter().position(|&i| i == cur));
        let next_pos = match pos {
            Some(p) => (p as isize + delta).rem_euclid(indices.len() as isize) as usize,
            None => {
                if delta < 0 {
                    indices.len() - 1
                } else {
                    0
                }
            }
        };
        let next = indices[next_pos];
        let entry = self.synth_ui.vital_library[next].clone();
        self.synth_ui.vital_index = Some(next);
        self.import_vital_path(entry.path);
    }

    pub(in crate::ui) fn choose_vital_file(&mut self, cx: &mut Context<Self>) {
        if self.synth_ui.vital_picker.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import preset (.vital, .vitalbank, .fxp)".into()),
        });
        self.synth_ui.vital_picker = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.synth_ui.vital_picker = None;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.import_vital_path(path.clone());
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open the .vital file picker".into(),
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn import_vital_path(&mut self, path: PathBuf) {
        if self.synth.params.engine == SynthEngineKind::Lab440 {
            self.status_message = "Open Vitalis to import this bank".into();
            return;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "vitalbank" || ext == "bank" || ext == "zip" {
            match vital_import::extract_vitalbank(&path) {
                Ok(entries) if !entries.is_empty() => {
                    let count = entries.len();
                    let first = entries[0].path.clone();
                    self.synth_ui.vital_library = vital_import::discover_vital_presets();
                    self.synth_ui.vital_library_loaded = true;
                    self.synth_ui.vital_index = self
                        .synth_ui
                        .vital_library
                        .iter()
                        .position(|e| e.path == first);
                    self.import_vital_path(first);
                    self.status_message = format!(
                        "Imported .vitalbank ({count} presets) · {}",
                        self.synth.name()
                    );
                }
                Ok(_) => {
                    self.status_message =
                        "The .vitalbank archive contained no .vital presets".into();
                }
                Err(e) => self.status_message = format!("Import .vitalbank: {e}"),
            }
            return;
        }
        if ext == "fxp" {
            match serum_import::load_serum_fxp_file(&path) {
                Ok((params, summary)) => {
                    self.synth_ui.lab_preview = Default::default();
                    self.synth.params = params;
                    self.push_all_synth_live();
                    self.track_revision = self.track_revision.wrapping_add(1);
                    self.status_message = format!(
                        "Serum .fxp · {} ({}) · {} real WT(s) ({})",
                        summary.name, summary.style, summary.decoded_wts, summary.osc_a_wt
                    );
                }
                Err(e) => self.status_message = format!("Import .fxp: {e}"),
            }
            return;
        }
        match vital_import::load_vital_file(&path) {
            Ok((params, summary)) => {
                self.synth_ui.lab_preview = Default::default();
                self.synth.params = params;
                self.push_all_synth_live();
                self.track_revision = self.track_revision.wrapping_add(1);
                self.status_message = format!(
                    "Vital · {} ({}) · {} mod(s) · {} real WT(s) ({})",
                    summary.name,
                    summary.style,
                    summary.mapped_mods,
                    summary.decoded_wts,
                    summary.osc_a_wt
                );
            }
            Err(e) => self.status_message = format!("Import .vital: {e}"),
        }
    }

    pub(in crate::ui) fn save_user_synth_preset(&mut self) {
        self.synth_ui.ensure_user_presets_loaded();
        let Some(dir) = user_presets_dir() else {
            self.status_message = "Local presets directory not found".into();
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.status_message = format!("Could not create presets folder: {e}");
            return;
        }
        let mut n = self.synth_ui.user_presets.len() + 1;
        let engine_short = self.synth.params.engine.label().replace('/', "-");
        let label = if self.synth.params.engine == SynthEngineKind::Lab440 {
            let original = self
                .synth
                .params
                .preset_name
                .trim_start_matches("Lab 440 · ")
                .split(" #")
                .next()
                .unwrap_or("Lab 440");
            original.to_owned()
        } else {
            format!("Custom {engine_short}")
        };
        let (name, file) = loop {
            let name = format!("{label} #{n}");
            let slug: String = name
                .chars()
                .take(110)
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '-' {
                        c.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect();
            let path = dir.join(format!("{slug}-{n}.json"));
            if !path.exists() && !self.synth_ui.user_presets.iter().any(|p| p.name == name) {
                break (name, path);
            }
            n += 1;
        };
        let p = self.synth_snapshot(self.active_synth_id);
        let mut voice_map = serde_json::Map::new();
        for (pid, val) in p.all_param_pairs() {
            if pid >= 20 {
                voice_map.insert(pid.to_string(), serde_json::json!(val));
            }
        }
        let payload = serde_json::json!({
            "version": 2,
            "preset_name": name,
            "engine": p.engine as u8,
            "room": p.room as u8,
            "distance": p.distance,
            "shape": p.shape,
            "tone": p.tone,
            "body": p.body,
            "motion": p.motion,
            "mode": p.mode as u8,
            "time": p.time,
            "touch": p.touch,
            "glide": p.glide,
            "gain": p.gain,
            "voice_params": voice_map,
        });
        match serde_json::to_string_pretty(&payload)
            .map_err(|e| e.to_string())
            .and_then(|s| {
                use std::io::Write;
                let mut output = std::fs::File::create_new(&file).map_err(|e| e.to_string())?;
                output.write_all(s.as_bytes()).map_err(|e| e.to_string())
            }) {
            Ok(()) => {
                self.synth.params.preset_name = name.clone();
                self.synth_ui.user_presets = load_user_presets();
                if self.synth.params.engine == SynthEngineKind::Lab440 {
                    self.synth_ui.preset_query.clear();
                    self.synth_ui.preset_source = PresetSource::User;
                    self.synth_ui.preset_scroll.scroll_to_item(0);
                }
                self.track_revision = self.track_revision.wrapping_add(1);
                self.status_message = format!("Preset saved · {name}");
            }
            Err(e) => self.status_message = format!("Could not save preset: {e}"),
        }
    }

    pub(in crate::ui) fn update_synth_stage_drag(&mut self, position: Point<Pixels>) -> bool {
        if !self.synth_ui.stage_drag {
            return false;
        }
        let Some(bounds) = self.synth_ui.stage_bounds.get() else {
            return false;
        };
        let w = f32::from(bounds.size.width).max(1.0);
        let h = f32::from(bounds.size.height).max(1.0);
        let nx = ((f32::from(position.x) - f32::from(bounds.origin.x)) / w).clamp(0.0, 1.0);
        let ny = ((f32::from(position.y) - f32::from(bounds.origin.y)) / h).clamp(0.0, 1.0);
        if self.synth.params.engine == SynthEngineKind::Choir {
            self.set_synth_voice_param(param::SHAPE, nx);
            self.set_synth_voice_param(param::TONE, ny);
            self.status_message = format!(
                "Hay Choir · Front {:.0}% · Open {:.0}%",
                100. * nx,
                100. * ny
            );
            return true;
        }
        let distance = (1.0 - ny).clamp(0.0, 1.0);
        self.set_synth_voice_param(param::TONE, nx);
        self.set_synth_voice_param(param::DISTANCE, distance);
        self.status_message = format!(
            "Hay Synth · Tone {:.0}% · Distance {:.0}%",
            nx * 100.0,
            distance * 100.0
        );
        true
    }

    pub(in crate::ui) fn update_synth_drag(
        &mut self,
        position: Point<Pixels>,
        dragging: bool,
        fine: bool,
    ) -> bool {
        if !dragging {
            return self.finish_synth_drag();
        }
        if self.synth_ui.stage_drag {
            return self.update_synth_stage_drag(position);
        }
        if let Some(drag) = self.synth_ui.canvas_drag {
            self.apply_synth_canvas_drag(drag, position, fine);
            return true;
        }
        if let Some(drag) = self.synth_ui.knob_drag {
            let span = (drag.max - drag.min).max(1e-4);
            let pixels = f32::from(drag.origin_y - position.y);
            let delta = crate::ui::components::knob::drag_delta(pixels, fine) * span;
            let next = (drag.start_val + delta).clamp(drag.min, drag.max);
            self.set_synth_voice_param(drag.param_id, next);
            self.status_message = format!(
                "{} · {}",
                self.synth_family(self.active_synth_id),
                if self.synth.params.engine == SynthEngineKind::Choir {
                    choir::readout(drag.param_id, next)
                } else {
                    format_synth_param_value(drag.param_id, next)
                }
            );
            return true;
        }
        false
    }

    pub(in crate::ui) fn finish_synth_drag(&mut self) -> bool {
        let had = self.synth_ui.dragging();
        self.synth_ui.stage_drag = false;
        self.synth_ui.knob_drag = None;
        self.synth_ui.canvas_drag = None;
        had
    }
}

pub(in crate::ui) use super::lab_controls::format_synth_param_value;

#[cfg(test)]
mod instrument_banks {
    use super::*;
    #[test]
    fn lab440_browser_never_crosses_between_instruments() {
        let mut ui = SynthUi::default();
        for params in [lab440::preset(7), SynthParams::init_clean()] {
            ui.user_presets.push(SynthPresetEntry {
                name: "Custom".into(),
                category: "User".into(),
                params,
            });
        }
        for lab in [false, true] {
            let bank = ui.presets_for(lab);
            assert!(bank.len() > 1);
            assert_eq!(bank.iter().filter(|p| p.name == "Custom").count(), 1);
            assert!(
                bank.iter()
                    .all(|p| (p.params.engine == SynthEngineKind::Lab440) == lab)
            );
        }
    }
}

impl DawApp {
    pub(in crate::ui) fn lab_trace(&self, seconds: f64) -> Option<(Vec<[f32; 2]>, f64)> {
        if let Some(player) = &self.player
            && player.has_instrument(self.active_synth_id)
        {
            player.lfo_wave(self.active_synth_id, seconds)
        } else {
            self.synth.lfo_wave(seconds)
        }
    }
}
