//! Track ownership and gating decisions for live monitoring.
use super::*;
impl DawApp {
    fn monitor_enabled(&self, mode: MonitorMode, track: TrackId, audible: bool) -> bool {
        audible
            && match mode {
                MonitorMode::Off => false,
                MonitorMode::In => true,
                MonitorMode::Auto => {
                    self.player.is_none()
                        || self
                            .audio_recorder
                            .as_ref()
                            .is_some_and(|r| r.track_id == track)
                }
            }
    }

    pub(in crate::ui) fn track_monitor_mode(&self, track_id: TrackId) -> MonitorMode {
        self.input_monitor
            .as_ref()
            .filter(|m| m.track_id == track_id)
            .map_or(MonitorMode::Off, |m| m.mode)
    }

    pub(in crate::ui) fn active_monitor_mode(&self) -> MonitorMode {
        self.input_monitor
            .as_ref()
            .map_or(MonitorMode::Off, |m| m.mode)
    }

    pub(in crate::ui) fn input_monitor_peak(&self) -> f32 {
        self.input_monitor
            .as_ref()
            .map_or(0.0, |m| m.monitor.input_peak().max(m.monitor.output_peak()))
    }

    pub(in crate::ui) fn input_monitor_latency(
        &self,
    ) -> Option<crate::audio::input_monitor::MonitorLatency> {
        self.input_monitor.as_ref().map(|m| m.monitor.latency())
    }

    pub(in crate::ui) fn estimated_monitor_latency(
        &self,
    ) -> crate::audio::input_monitor::MonitorLatency {
        if let Some(live) = self.input_monitor_latency() {
            return live;
        }
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        let buf = self.settings.audio.saved.buffer_frames.unwrap_or(256);
        let fx_pdc = self
            .effect_rack(self.cursor_row)
            .map_or(0, |r| r.latency_samples().min(u64::from(u32::MAX)) as u32);
        crate::audio::input_monitor::MonitorLatency {
            sample_rate: rate,
            io_buffer_frames: buf.saturating_mul(2),
            ring_frames: buf,
            fx_pdc_frames: fx_pdc,
        }
    }

    pub(in crate::ui) fn toggle_input_monitor(&mut self) {
        let current = self.active_monitor_mode();
        if current == MonitorMode::Off {
            self.set_track_monitor_mode(None, MonitorMode::In);
        } else {
            self.set_track_monitor_mode(None, MonitorMode::Off);
        }
    }

    pub(in crate::ui) fn cycle_track_monitor(&mut self, track_index: Option<usize>) {
        let target = track_index.unwrap_or(self.cursor_row);
        let current = self
            .tracks
            .get(target)
            .map_or(MonitorMode::Off, |t| self.track_monitor_mode(t.id));
        self.set_track_monitor_mode(Some(target), current.next());
    }

    pub(in crate::ui) fn set_track_monitor_mode(
        &mut self,
        track_index: Option<usize>,
        mode: MonitorMode,
    ) {
        if mode == MonitorMode::Off {
            if self.input_monitor.take().is_some() {
                self.status_message = "🎧 Input monitoring disabled".into();
            }
            return;
        }
        if self.settings.audio.saved.system_audio() {
            self.input_monitor = None;
            self.status_message = self.tr("audio.loopback_hint").into();
            return;
        }
        let Some(target) = self.resolve_audio_record_track(track_index) else {
            self.status_message = "Select an audio track to monitor".into();
            return;
        };
        let track_id = self.tracks[target].id;
        let track_name = self.tracks[target].name.to_string();
        self.sync_vst_effects();
        let rack = self.effect_rack(target);
        let fx_gain = self.own_track_fx_gain(target);
        let mix = effective_mix(&self.tracks, &self.track_levels, &self.track_pans, target);

        if let Some(active) = &mut self.input_monitor {
            active.track_id = track_id;
            active.mode = mode;
            let device_name = active.monitor.input_device_name.clone();
            self.sync_input_monitor();
            let mode_txt = match mode {
                MonitorMode::In => "IN (always active with FX)",
                MonitorMode::Auto => "AUTO (active when Stopped / Recording)",
                MonitorMode::Off => "OFF",
            };
            self.status_message =
                format!("🎧 Monitoring {mode_txt} on \"{track_name}\" · {device_name}");
            return;
        }

        match InputMonitor::start(
            &self.settings.audio.saved,
            self.audio_record_stereo,
            self.monitor_enabled(mode, track_id, mix.audible),
            rack,
            fx_gain,
            mix.gain,
            mix.pan,
        ) {
            Ok(monitor) => {
                let device_name = monitor.input_device_name.clone();
                let ch_label = if self.audio_record_stereo && monitor.has_pair {
                    "Stereo"
                } else {
                    "Mono"
                };
                self.input_monitor = Some(ActiveInputMonitor {
                    monitor,
                    track_id,
                    mode,
                });
                self.sync_input_monitor();
                let mode_txt = match mode {
                    MonitorMode::In => "IN (always active with FX)",
                    MonitorMode::Auto => "AUTO (active when Stopped / Recording)",
                    MonitorMode::Off => "OFF",
                };
                self.status_message = format!(
                    "🎧 Monitoring {mode_txt} on \"{track_name}\" · {device_name} ({ch_label})"
                );
            }
            Err(error) => {
                self.status_message = format!("Input monitoring: {error}");
            }
        }
    }

    pub(in crate::ui) fn sync_input_monitor(&mut self) {
        let Some(active) = &self.input_monitor else {
            return;
        };
        if active.monitor.failed() {
            self.input_monitor = None;
            self.status_message = "Monitoring audio input disconnected".into();
            return;
        }
        let Some(index) = self.tracks.iter().position(|t| t.id == active.track_id) else {
            self.input_monitor = None;
            return;
        };
        let rack = self.effect_rack(index);
        let fx_gain = self.own_track_fx_gain(index);
        let mix = effective_mix(&self.tracks, &self.track_levels, &self.track_pans, index);
        let should_hear = self.monitor_enabled(active.mode, active.track_id, mix.audible);
        active.monitor.set_fx(rack, fx_gain);
        active.monitor.set_mix(mix.gain, mix.pan);
        active.monitor.set_stereo(self.audio_record_stereo);
        active.monitor.set_active(should_hear);
        let bpm = self.timeline.tempo.bpm() as f32;
        for effect in self.lua_components.instances.values() {
            effect.set_bpm(bpm);
        }
    }
}
