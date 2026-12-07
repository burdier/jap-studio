//! Hay Synth UI controller (Stage + Voice Lab + Mod Matrix, JSON presets, and audio).
use crate::{
    instruments::synth::{SYNTH_ID, Synth},
    ui::DawApp,
};
use elevate::{
    devices::{
        serum_import,
        synth::{
            EnvelopeMode, FACTORY_PRESETS, MATRIX_SLOTS, ModSlot, ModSource, ModTarget, RoomKind,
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
            Self::HayNative => "Hay Synth",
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
    Pad,
    Keys,
    Pluck,
    Vocal,
    Texture,
    FxSeq,
}

impl PresetCategory {
    pub const ALL: [Self; 9] = [
        Self::All,
        Self::Bass,
        Self::Lead,
        Self::Pad,
        Self::Keys,
        Self::Pluck,
        Self::Vocal,
        Self::Texture,
        Self::FxSeq,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Bass => "Bass",
            Self::Lead => "Lead",
            Self::Pad => "Pad",
            Self::Keys => "Keys",
            Self::Pluck => "Pluck / Bell",
            Self::Vocal => "Vocal",
            Self::Texture => "Texture",
            Self::FxSeq => "FX / Seq",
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
    let text = format!("{} {}", raw_cat.to_lowercase(), name.to_lowercase());
    let upper = name.to_uppercase();
    if text.contains("bass")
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
        || text.contains("bell")
        || text.contains("harp")
        || text.contains("guitar")
        || text.contains("mallet")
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

#[derive(Default)]
pub(super) struct SynthUi {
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
    pub lfo_epoch: Option<std::time::Instant>,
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
        if !self.vital_library_loaded {
            self.vital_library_loaded = true;
            self.vital_library = vital_import::discover_vital_presets();
        }
    }

    pub fn all_presets(&self) -> Vec<SynthPresetEntry> {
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
        list.extend(self.user_presets.iter().cloned());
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
        if id == self.active_synth_id {
            return;
        }
        let Some(next) = self.synth_instances.remove(&id) else {
            return;
        };
        let previous = std::mem::replace(&mut self.synth, next);
        self.synth_instances.insert(self.active_synth_id, previous);
        self.active_synth_id = id;
    }

    pub(in crate::ui) fn synth_track(&self) -> Option<usize> {
        self.tracks
            .iter()
            .position(|t| t.instrument == Some(self.active_synth_id))
    }

    pub(in crate::ui) fn synth_snapshot(&self, id: InstrumentId) -> SynthParams {
        if id == self.active_synth_id {
            self.synth.snapshot()
        } else {
            self.synth_instances
                .get(&id)
                .map(|s| s.snapshot())
                .unwrap_or_default()
        }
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
            track.name = "Hay Synth".into();
            track.kind = TrackKind::Synth;
            self.add_synth(self.cursor_row);
        }
    }

    pub(in crate::ui) fn add_synth(&mut self, track: usize) {
        if track >= self.tracks.len() {
            return;
        }
        if self.tracks[track].kind == TrackKind::Group {
            self.status_message = "Add Hay Synth to a child track of the Thread".into();
            return;
        }
        let resume = self.capture_live_playback();
        self.stop_all();
        self.synth_ui.ensure_user_presets_loaded();
        let id = self
            .tracks
            .get(track)
            .and_then(|t| t.instrument)
            .filter(|id| self.is_synth_id(*id))
            .unwrap_or_else(|| {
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
        self.track_revision = self.track_revision.wrapping_add(1);
        self.cursor_row = track;
        self.open_track_instrument(self.tracks[track].id);
        self.sync_midi_focus();
        self.publish_track_fx();
        self.resume_live_playback(resume);
        self.status_message = format!(
            "Hay Synth · {} ({}) · M toggles MIDI keyboard",
            self.synth.name(),
            self.synth.params.engine.label()
        );
    }

    pub(in crate::ui) fn synth_note_on(&mut self, note: u8, velocity: u8) {
        let Some(track) = self.synth_track() else {
            return;
        };
        let now = std::time::Instant::now();
        self.synth_ui.note_started_at = Some(now);
        self.synth_ui.note_released_at = None;
        if self.synth_ui.lfo_epoch.is_none() || self.synth.params.voice.lfo1_retrigger {
            self.synth_ui.lfo_epoch = Some(now);
        }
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

    pub(in crate::ui) fn apply_matrix_template(&mut self, template: usize) {
        let slots: &[ModSlot] = match template {
            0 => &[
                ModSlot {
                    source: ModSource::Lfo1,
                    target: ModTarget::FilterCutoff,
                    amount: 0.55,
                },
                ModSlot {
                    source: ModSource::Lfo1,
                    target: ModTarget::OscAPos,
                    amount: 0.40,
                },
                ModSlot {
                    source: ModSource::Velocity,
                    target: ModTarget::DistDrive,
                    amount: 0.35,
                },
            ],
            1 => &[
                ModSlot {
                    source: ModSource::Distance,
                    target: ModTarget::NoiseLevel,
                    amount: 0.42,
                },
                ModSlot {
                    source: ModSource::Distance,
                    target: ModTarget::ChorusMix,
                    amount: 0.50,
                },
                ModSlot {
                    source: ModSource::Distance,
                    target: ModTarget::OscADetune,
                    amount: 0.30,
                },
                ModSlot {
                    source: ModSource::Tone,
                    target: ModTarget::OscAWarp,
                    amount: 0.45,
                },
            ],
            _ => &[
                ModSlot {
                    source: ModSource::Velocity,
                    target: ModTarget::OscAPos,
                    amount: 0.55,
                },
                ModSlot {
                    source: ModSource::Velocity,
                    target: ModTarget::FilterCutoff,
                    amount: 0.45,
                },
                ModSlot {
                    source: ModSource::Env2,
                    target: ModTarget::OscAWarp,
                    amount: 0.50,
                },
                ModSlot {
                    source: ModSource::Random,
                    target: ModTarget::Pan,
                    amount: 0.25,
                },
            ],
        };
        for i in 0..MATRIX_SLOTS {
            let s = slots.get(i).copied().unwrap_or_default();
            self.set_synth_voice_param(param::matrix_source(i), s.source as u8 as f32);
            self.set_synth_voice_param(param::matrix_target(i), s.target as u8 as f32);
            self.set_synth_voice_param(param::matrix_amount(i), s.amount);
        }
        self.status_message = match template {
            0 => "Matrix · \"Vital Wobble\" template applied".into(),
            1 => "Matrix · \"XY Space Morph\" template applied (drag in Stage XY)".into(),
            _ => "Matrix · \"Expressive Touch\" template applied".into(),
        };
    }

    pub(in crate::ui) fn current_synth_preset_index(&self) -> Option<usize> {
        let presets = self.synth_ui.all_presets();
        presets
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&self.synth.params.preset_name))
    }

    pub(in crate::ui) fn apply_synth_preset_index(&mut self, index: usize) {
        self.synth_ui.ensure_user_presets_loaded();
        let presets = self.synth_ui.all_presets();
        let Some(entry) = presets.get(index) else {
            return;
        };
        self.synth.params = entry.params.clone();
        self.push_all_synth_live();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.status_message = format!(
            "Hay Synth · {} ({} · {})",
            entry.name,
            entry.category,
            entry.params.engine.label()
        );
    }

    pub(in crate::ui) fn step_synth_preset(&mut self, delta: isize) {
        self.synth_ui.ensure_user_presets_loaded();
        // When using an external bank (.vital / .fxp), ◀ ▶ navigates within the same bank/filter.
        if self.synth_ui.vital_index.is_some()
            || matches!(
                self.synth_ui.preset_source,
                PresetSource::ExternalVital | PresetSource::SerumFxp
            )
        {
            if !self.synth_ui.vital_library.is_empty() {
                self.step_vital_preset(delta);
                return;
            }
        }
        let presets = self.synth_ui.all_presets();
        if presets.is_empty() {
            return;
        }
        let current = self.current_synth_preset_index().unwrap_or(0);
        let len = presets.len() as isize;
        let next = (current as isize + delta).rem_euclid(len) as usize;
        self.apply_synth_preset_index(next);
    }

    pub(in crate::ui) fn reset_synth_init(&mut self) {
        self.synth.params = SynthParams::init_clean();
        self.synth_ui.vital_index = None;
        self.push_all_synth_live();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.status_message = "Hay Synth · Reset to Init".into();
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
        let n = self.synth_ui.user_presets.len() + 1;
        let engine_short = self.synth.params.engine.label().replace('/', "-");
        let name = format!("Custom {engine_short} #{n}");
        self.synth.params.preset_name = name.clone();
        let p = &self.synth.params;
        let mut voice_map = serde_json::Map::new();
        for (pid, val) in p.all_param_pairs() {
            if pid >= 20 {
                voice_map.insert(pid.to_string(), serde_json::json!(val));
            }
        }
        let payload = serde_json::json!({
            "version": 2,
            "preset_name": p.preset_name,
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
        let slug: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        let file = dir.join(format!("{slug}.json"));
        match serde_json::to_string_pretty(&payload)
            .map_err(|e| e.to_string())
            .and_then(|s| std::fs::write(&file, s).map_err(|e| e.to_string()))
        {
            Ok(()) => {
                self.synth_ui.user_presets = load_user_presets();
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
            let scale = if fine { 900.0 } else { 150.0 };
            let span = (drag.max - drag.min).max(1e-4);
            let delta = (f32::from(drag.origin_y - position.y) / scale) * span;
            let next = (drag.start_val + delta).clamp(drag.min, drag.max);
            self.set_synth_voice_param(drag.param_id, next);
            self.status_message = format!(
                "Hay Synth · {}",
                format_synth_param_value(drag.param_id, next)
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

pub(in crate::ui) fn format_synth_param_value(param_id: u16, value: f32) -> String {
    match param_id {
        param::OSC_A_SEMI | param::OSC_B_SEMI => format!("{:+.0} st", value.round()),
        param::OSC_B_FINE => format!("{:+.0} ct", value * 50.0),
        param::OSC_A_UNISON | param::OSC_B_UNISON => format!("{}x", value.round() as u8),
        other if other >= param::MATRIX_BASE && (other - param::MATRIX_BASE) % 3 == 2 => {
            format!("{:+.0}%", value * 100.0)
        }
        _ => format!("{:.0}%", value * 100.0),
    }
}
