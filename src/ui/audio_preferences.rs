//! Shared configuration for controls and commands. Device discovery and validation run on background workers.
mod commands;
mod hardware;
mod probe;
mod profile;
mod selector_models;
mod selectors;
use super::DawApp;
use crate::audio::device::{self, AudioConfig, DeviceInventory};
use gpui::{AppContext, Context, Task};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AudioField {
    Driver,
    Output,
    Input,
    Rate,
    Buffer,
    OutputPair,
    InputChannel,
}
#[derive(Clone, PartialEq, Eq)]
pub(super) enum AudioChange {
    Driver(Option<String>),
    Output(Option<String>),
    Input(Option<String>),
    Rate(Option<u32>),
    Buffer(Option<u32>),
    OutputPair(u16),
    OutputRoute(String, u16),
    InputChannel(u16),
}
#[derive(Default)]
pub(super) struct AudioPreferences {
    pub saved: AudioConfig,
    pub draft: AudioConfig,
    pub inventory: DeviceInventory,
    pub focus_request: Option<AudioField>,
    pub selectors: std::collections::HashMap<gpui::WindowId, selectors::AudioSelectors>,
    pub message: Option<(bool, String)>,
    pub show_outputs: bool,
    pub show_inventory: bool,
    pub busy: bool,
    pub scanning: bool,
    pub task: Option<Task<()>>,
    pub scan_task: Option<Task<()>>,
    pending_use: Option<(bool, String)>,
    pub measured_output: Option<(u32, u32)>,
    pub probe: Option<crate::audio::device_probe::DeviceProbe>,
}
impl DawApp {
    pub(in crate::ui) fn open_audio_settings(&mut self, cx: &mut Context<Self>) {
        self.open_settings();
        self.settings.audio.show_inventory = false;
        self.settings.category = super::settings::SettingsCategory::Audio;
        self.refresh_audio_devices(cx);
    }
    pub(in crate::ui) fn refresh_audio_devices(&mut self, cx: &mut Context<Self>) {
        if self.settings.audio.scanning || self.settings.audio.busy {
            return;
        }
        self.settings.audio.show_outputs = false;
        self.settings.audio.scanning = true;
        self.settings.audio.measured_output = None;
        let config = self.settings.audio.draft.clone();
        let host = config.host.clone();
        let work = cx.background_spawn(async move { device::scan(&config) });
        self.settings.audio.scan_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.settings.audio.scanning = false;
                this.settings.audio.scan_task = None;
                if this.settings.audio.draft.host != host {
                    this.refresh_audio_devices(cx);
                    return;
                }
                match result {
                    Ok(inventory) => {
                        this.settings.audio.message = Some((
                            true,
                            format!(
                                "{} interfaces found · {}",
                                inventory.devices.len(),
                                inventory.host
                            ),
                        ));
                        this.settings.audio.inventory = inventory;
                        if let Some((input, value)) = this.settings.audio.pending_use.take() {
                            this.use_audio_device(input, &value, cx);
                        }
                    }
                    Err(error) => {
                        this.settings.audio.inventory = Default::default();
                        this.settings.audio.pending_use = None;
                        this.audio_message(false, error);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(in crate::ui) fn change_audio_setting(
        &mut self,
        change: AudioChange,
        cx: &mut Context<Self>,
    ) {
        if self.settings.audio.busy {
            return;
        }
        let audio = &mut self.settings.audio;
        audio.show_outputs = false;
        audio.focus_request = None;
        audio.message = None;
        audio.probe = None;
        audio.measured_output = None;
        let driver = matches!(change, AudioChange::Driver(_));
        match change {
            AudioChange::Driver(value) => {
                audio.draft.host = value;
                audio.draft.output = None;
                audio.draft.input = None;
                audio.draft.output_pair = 0;
                audio.draft.input_channel = 0;
                audio.draft.sample_rate = None;
                audio.draft.buffer_frames = None;
                audio.inventory = Default::default();
            }
            AudioChange::Output(value) => {
                audio.draft.output = value;
                audio.draft.output_pair = 0;
            }
            AudioChange::Input(value) => {
                audio.draft.input = value;
                audio.draft.input_channel = 0;
            }
            AudioChange::Rate(value) => audio.draft.sample_rate = value,
            AudioChange::Buffer(value) => audio.draft.buffer_frames = value,
            AudioChange::OutputPair(value) => audio.draft.output_pair = value,
            AudioChange::OutputRoute(id, first) => {
                audio.draft.output = Some(id);
                audio.draft.output_pair = first;
            }
            AudioChange::InputChannel(value) => {
                audio.draft.input_channel = if audio.draft.system_audio() { 0 } else { value }
            }
        }
        if driver {
            self.refresh_audio_devices(cx);
        }
        cx.notify();
    }
    pub(in crate::ui) fn apply_audio_settings(&mut self, cx: &mut Context<Self>) {
        self.validate_audio_settings(true, cx);
    }

    pub(in crate::ui) fn check_audio_buffer(&mut self, cx: &mut Context<Self>) {
        self.validate_audio_settings(false, cx);
    }

    fn validate_audio_settings(&mut self, apply: bool, cx: &mut Context<Self>) {
        if self.transport_active() || self.is_any_recording() {
            self.audio_message(false, self.tr("audio.apply_hint").into());
            cx.notify();
            return;
        }
        if self.settings.audio.busy || self.settings.audio.scanning {
            self.audio_message(false, "Wait for the audio query to finish".into());
            return;
        }
        self.settings.audio.probe = None;
        self.settings.audio.show_outputs = false;
        self.settings.audio.busy = true;
        let config = self.settings.audio.draft.clone();
        let candidate = config.clone();
        self.settings.audio.measured_output = None;
        self.settings.audio.message = None;
        let work = cx.background_spawn(async move {
            let (description, shared_or_unknown) = candidate.validate_route()?;
            let observed = (!apply || shared_or_unknown)
                .then(|| crate::audio::device_probe::DeviceProbe::measure_output(&candidate))
                .transpose()?;
            Ok::<_, String>((description, observed))
        });
        self.settings.audio.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.settings.audio.task = None;
                this.settings.audio.busy = false;
                match result {
                    Ok((description, observed)) if this.settings.audio.draft == config => {
                        if this.transport_active() || this.is_any_recording() {
                            this.audio_message(
                                false,
                                "Stop playback before switching audio devices".into(),
                            );
                            cx.notify();
                            return;
                        }
                        this.settings.audio.measured_output = observed;
                        if !apply {
                            this.audio_message(true, this.tr("audio.buffer_checked").into());
                            cx.notify();
                            return;
                        }
                        let old = &this.settings.audio.saved;
                        let same_route = old.host == config.host
                            && old.input == config.input
                            && old.input_channel == config.input_channel
                            && old.output == config.output
                            && old.output_pair == config.output_pair
                            && !config.system_audio();
                        let resume = if old != &config {
                            this.tail_player = None;
                            this.input_monitor
                                .take()
                                .filter(|_| same_route)
                                .map(|m| (m.track_id, m.mode))
                        } else {
                            None
                        };
                        this.instrument.configure_audio(config.clone());
                        for piano in this.piano_instances.values_mut() {
                            piano.configure_audio(config.clone());
                        }
                        this.sampler.configure_audio(config.clone());
                        this.synth.configure_audio(config.clone());
                        for synth in this.synth_instances.values_mut() {
                            synth.configure_audio(config.clone());
                        }
                        this.vst_reloads = this
                            .tracks
                            .iter()
                            .filter_map(|track| {
                                let id = track.instrument?;
                                let vst = if id == this.vst.id {
                                    Some(&this.vst)
                                } else {
                                    this.vst_instances.get(&id)
                                }?;
                                let preset = vst.editor().and_then(|editor| {
                                    editor
                                        .capture_project_preset()
                                        .ok()
                                        .or_else(|| editor.project_preset().ok())
                                });
                                Some((track.id, vst.bundle.clone()?, vst.class.clone(), preset))
                            })
                            .collect();
                        this.vst.unload();
                        for vst in this.vst_instances.values_mut() {
                            vst.unload();
                        }
                        this.settings.audio.saved = config.clone();
                        this.prepare_playback_sources();
                        this.clear_audio_output_error();
                        this.prepare_sampler(cx);
                        if let Some((track_id, mode)) = resume
                            && let Some(index) = this.tracks.iter().position(|t| t.id == track_id)
                        {
                            this.set_track_monitor_mode(Some(index), mode);
                        }
                        let monitor_error = resume.is_some() && this.input_monitor.is_none();
                        match profile::save(&config) {
                            Ok(()) if monitor_error => this.audio_message(
                                false,
                                format!("{description} · {}", this.status_message),
                            ),
                            Ok(()) => this.audio_message(
                                true,
                                format!("{description} · saved. Press Play to use it."),
                            ),
                            Err(error) => this.audio_message(
                                false,
                                format!("Applied for this session only; could not save: {error}"),
                            ),
                        }
                    }
                    Ok(_) => this.audio_message(
                        false,
                        "Configuration changed during validation; please apply again".into(),
                    ),
                    Err(error) => {
                        // A rejected draft leaves the active output untouched.
                        this.audio_message(false, error);
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
    pub(in crate::ui) fn restore_audio_settings(&mut self) {
        if self.settings.audio.busy {
            return;
        }
        self.settings.audio.probe = None;
        self.settings.audio.show_outputs = false;
        self.settings.audio.measured_output = None;
        self.settings.audio.draft = self.settings.audio.saved.clone();
        self.settings.audio.focus_request = None;
        self.settings.audio.message = None;
    }
    pub(in crate::ui) fn audio_message(&mut self, success: bool, message: String) {
        self.status_message = message.clone();
        self.settings.audio.message = Some((success, message));
    }
    pub(in crate::ui) fn use_audio_device(
        &mut self,
        input: bool,
        value: &str,
        cx: &mut Context<Self>,
    ) {
        if self.settings.audio.scanning || self.settings.audio.inventory.host.is_empty() {
            self.settings.audio.pending_use = Some((input, value.to_string()));
            self.open_audio_settings(cx);
            return;
        }
        match self.settings.audio.inventory.resolve(value, input) {
            Ok(id) => {
                self.change_audio_setting(
                    if input {
                        AudioChange::Input(id)
                    } else {
                        AudioChange::Output(id)
                    },
                    cx,
                );
                self.apply_audio_settings(cx);
            }
            Err(error) => self.audio_message(false, error),
        }
    }
}
