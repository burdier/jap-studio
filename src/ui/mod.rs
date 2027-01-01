//! GPUI boundary. Visual state lives here; musical data lives in elevate::musical.
mod action_form;
mod app;
mod audio_actions;
mod audio_feedback;
mod audio_preferences;
mod audio_record;
mod audio_to_midi;
mod automation_picker;
mod clip_actions;
mod clip_clipboard;
mod clip_menu;
mod collect;
mod command_suggestions;
mod components;
mod cursor_fx;
mod design;
mod detached;
mod env_follower;
mod explorer;
mod explorer_host;
mod export;
mod export_preferences;
mod file_import;
mod file_playback;
mod fx;
mod general_note;
mod guitar;
mod history;
mod i18n;
mod icons;
mod input;
mod kit;
mod lab_controls;
mod lua_components;
mod lua_tools;
mod mcp;
mod mixer;
mod modulation;
mod navigation;
mod paint_sample;
mod palette;
mod pattern_editor;
mod piano_instances;
mod piano_roll;
mod profile;
mod project;
mod render;
mod repaint;
mod sample_editor;
mod sampler;
mod scripting;
mod settings;
mod shortcuts;
mod spectrum;
mod stems;
mod synth;
mod synth_curves;
mod synth_matrix_presets;
mod synth_mods;
mod themes;
mod time_grid;
mod timeline;
mod timing;
mod toolbar;
mod toy;
mod track_actions;
mod track_batch;
mod track_commit;
mod track_drag;
mod track_layout;
mod track_menu;
mod track_presentation;
mod track_scripts;
mod transport;
mod updates;
mod utility;
mod views;
mod vst;
mod weave;
mod window_frame;
mod wine_installer;
mod workspace_focus;
mod workspace_presets;

use crate::audio::{MidiHardwareIn, Player};
use crate::instruments::Piano;
use components::splitter::SplitDrag;
use cursor_fx::CursorFx;
use design::DesignSystem;
use elevate::musical::{
    clip::MidiCapture,
    controller::ComputerKeyboard,
    midi::MidiServer,
    midi_map::MidiMapper,
    model::InstrumentId,
    track::{Track, TrackId},
};
use gpui::{FocusHandle, ScrollHandle, WindowHandle};
use palette::Palette;
use pattern_editor::PatternEditor;
use piano_roll::PianoRoll;
use settings::SettingsUi;
use std::collections::HashMap;
use std::time::Instant;
use timeline::Timeline;

pub(crate) use app::run;

#[derive(Debug, Clone, Copy, PartialEq)]
enum CenterView {
    Arrangement,
    Session,
    Mixer,
}

// Private to the UI tree: views do not expose this state to audio or the musical core.
struct DawApp {
    repaint: repaint::Repaint,
    player: Option<Player>,
    tail_player: Option<Player>,
    file_playback: Option<file_playback::PendingPlayback>,
    playback_cache: crate::audio::PlaybackCache,
    drum_audition: Option<crate::audio::drums::DrumAudition>,
    drum_note_repeat: std::sync::Arc<crate::audio::drums::NoteRepeatControl>,
    audio_loop: Option<(f64, f64)>,
    pattern_loop_beats: Option<f64>,
    metronome: std::sync::Arc<crate::audio::metronome::MetronomeControl>,
    recording_waiting_count_in: bool,
    punch_in_out: bool,
    midi_overdub: bool,
    alt_modifier: bool,
    audio_recorder: Option<audio_record::ActiveAudioRecording>,
    audio_record_stereo: bool,
    input_monitor: Option<audio_record::ActiveInputMonitor>,
    instrument: Piano,
    piano_instances: HashMap<elevate::musical::model::InstrumentId, Piano>,
    sampler: crate::instruments::sampler::Sampler,
    active_sampler_id: elevate::musical::model::InstrumentId,
    sampler_instances:
        HashMap<elevate::musical::model::InstrumentId, crate::instruments::sampler::Sampler>,
    sampler_ui: sampler::SamplerUi,
    synth: crate::instruments::synth::Synth,
    active_synth_id: elevate::musical::model::InstrumentId,
    synth_instances:
        HashMap<elevate::musical::model::InstrumentId, crate::instruments::synth::Synth>,
    synth_ui: synth::SynthUi,
    vst: crate::instruments::vst::VstInstrument,
    vst_instances:
        HashMap<elevate::musical::model::InstrumentId, crate::instruments::vst::VstInstrument>,
    vst_reloads: std::collections::VecDeque<(
        TrackId,
        std::path::PathBuf,
        Option<String>,
        Option<elevate::musical::fx::VstPreset>,
    )>,
    vst_effects: vst::effects::VstEffects,
    vst_task: Option<gpui::Task<()>>,
    controller: ComputerKeyboard,
    midi_server: MidiServer,
    weave_rule: Result<Option<elevate::musical::weave::WeaveRule>, String>,
    midi_armed_tracks: std::collections::HashSet<TrackId>,
    hilo_branch_pulse: HashMap<InstrumentId, Instant>,
    midi_mapper: MidiMapper,
    midi_hw: MidiHardwareIn,
    midi_last_note: Option<u8>,
    midi_last_vel: u8,
    midi_pitch_bend: i16,
    _midi_hotplug_task: gpui::Task<()>,
    midi_capture: MidiCapture,
    midi_capture_source: Option<(InstrumentId, Option<TrackId>)>,
    midi_capture_is_mpc: bool,
    other_midi_captures: HashMap<(InstrumentId, Option<TrackId>), MidiCapture>,
    midi_event_ns_override: Option<u64>,
    session_epoch: Instant,
    instrument_window: Option<WindowHandle<gpui::base::Root>>,
    detached_windows: HashMap<detached::DetachedModuleKind, WindowHandle<gpui::base::Root>>,
    window_request: Option<bool>,
    palette: Palette,
    action_form: Option<action_form::ActionForm>,
    general_note: Option<general_note::GeneralNote>,
    wine_installer: Option<wine_installer::WineInstallerState>,
    settings: SettingsUi,
    toolbar_icons: icons::ToolbarBindings,
    cursor_fx: CursorFx,
    split_drag: Option<SplitDrag>,
    workspace_split_ratio: f32,
    explorer: explorer_host::ExplorerDock,
    fx: fx::FxDock,
    piano_ui: views::instrument_params::PianoUi,
    import_task: Option<gpui::Task<()>>,
    collect_task: Option<gpui::Task<()>>,
    audio_to_midi_task: Option<gpui::Task<()>>,
    stem_job: Option<stems::Job>,
    history: history::ProjectHistory,
    project: project::ProjectUi,
    script_task: Option<gpui::Task<()>>,
    lua_tools: lua_tools::LuaTools,
    lua_components: lua_components::LuaComponents,
    _mcp_host: Option<crate::mcp::McpHost>,
    _mcp_task: Option<gpui::Task<()>>,
    export_job: Option<crate::audio::export::ExportJob>,
    bounce_pending: Option<export::BounceTarget>,
    freeze_pending: Option<export::FreezeTarget>,
    freeze_queue: Vec<TrackId>,
    frozen_tracks: std::collections::HashMap<elevate::musical::track::TrackId, export::FrozenTrack>,
    utility: elevate::devices::utility_slot::UtilitySlot,
    utility_open: bool,
    master_chain: elevate::musical::fx::FxChain,
    ds: DesignSystem,
    focus_handle: FocusHandle,
    timeline: Timeline,
    lfo_ui: modulation::LfoUiState,
    env_ui: env_follower::EnvUiState,
    automation_picker: Option<automation_picker::AutomationPickerState>,
    vst_param_cache:
        HashMap<automation_picker::VstParamCacheKey, automation_picker::VstParamCacheEntry>,
    vst_param_tasks: HashMap<automation_picker::VstParamCacheKey, gpui::Task<()>>,
    pattern_editor: PatternEditor,
    paint_sample: paint_sample::PaintSampleTool,
    piano_roll: PianoRoll,
    toy: toy::Toy,
    clip_menu: Option<clip_menu::ClipMenu>,
    /// Color menu opened by right-clicking on a track header.
    track_color_menu: Option<(gpui::Point<gpui::Pixels>, usize)>,
    piano_roll_focus: FocusHandle,
    piano_roll_window: Option<WindowHandle<gpui::base::Root>>,
    tracks: Vec<Track>,
    track_revision: u64,
    selected_tracks: Vec<TrackId>,
    track_anchor: Option<TrackId>,
    bar_menu: Option<views::menu_bar::BarMenu>,
    track_menu: Option<track_menu::TrackMenu>,
    track_presentation: std::collections::HashMap<TrackId, track_layout::TrackPresentation>,
    track_levels: Vec<i32>,
    track_pans: Vec<i32>,
    track_control_drag: Option<views::tracks::TrackControlDrag>,
    mixer_drag: Option<mixer::MixerDrag>,
    track_reorder_drag: Option<track_drag::TrackReorderDrag>,
    track_scroll: ScrollHandle,
    tap_tempo: Vec<Instant>,
    command_open: bool,
    workspace_focus: workspace_focus::WorkspaceFocus,
    workspace_presets: workspace_presets::WorkspacePresets,
    center_view: CenterView,
    cursor_row: usize,
    command_buffer: String,
    cmd_selected: Option<usize>,
    last_key: String,
    status_message: String,
    audio_feedback: audio_feedback::AudioFeedback,
}
