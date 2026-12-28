//! Real-time audio recording on Arrangement tracks: coordinates `AudioRecorder`,
//! metronome count-in, transport, and inserting the resulting WAV clip.
mod monitor;
use super::DawApp;
use crate::audio::{
    AudioClip, AudioFile,
    input_monitor::{InputMonitor, MonitorMode},
    recorder::AudioRecorder,
};
use elevate::musical::track::{TrackId, TrackKind, effective_mix};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) struct ActiveInputMonitor {
    pub monitor: InputMonitor,
    pub track_id: TrackId,
    pub mode: MonitorMode,
}

pub(super) struct ActiveAudioRecording {
    pub recorder: AudioRecorder,
    pub track_index: usize,
    pub track_id: TrackId,
    pub track_name: String,
    pub start_beat: f64,
    take_loop: Option<(f64, f64)>,
    bpm: f64,
    pub waiting_count_in: bool,
    pub punch_waiting: bool,
}

impl DawApp {
    pub(in crate::ui) fn is_audio_recording(&self) -> bool {
        self.audio_recorder.is_some()
    }

    pub(in crate::ui) fn is_any_recording(&self) -> bool {
        self.midi_capture.is_recording() || self.audio_recorder.is_some()
    }

    pub(in crate::ui) fn active_punch_range(&self) -> Option<(f64, f64)> {
        self.audio_loop
            .or_else(|| {
                self.timeline.visible_time_selection().map(|(a, b)| {
                    (
                        a as f64 / elevate::musical::time::PPQ as f64,
                        b as f64 / elevate::musical::time::PPQ as f64,
                    )
                })
            })
            .filter(|&(start, end)| start.is_finite() && end.is_finite() && end > start)
    }

    pub(in crate::ui) fn toggle_punch_in_out(&mut self) {
        self.punch_in_out = !self.punch_in_out;
        self.status_message = if self.punch_in_out {
            if let Some((start, end)) = self.active_punch_range() {
                format!("Punch-In/Out ON [{:.2} .. {:.2} beats]", start, end)
            } else {
                "Punch-In/Out ON · set Loop Brace or Time Selection".into()
            }
        } else {
            "Punch-In/Out OFF".into()
        };
    }

    pub(in crate::ui) fn toggle_audio_record_stereo(&mut self) {
        if self.settings.audio.saved.system_audio() {
            self.status_message = self.tr("audio.loopback_hint").into();
            return;
        }
        self.audio_record_stereo = !self.audio_record_stereo;
        if let Some(mon) = &self.input_monitor {
            mon.monitor.set_stereo(self.audio_record_stereo);
        }
        self.status_message = format!(
            "Audio input: {} mode",
            if self.audio_record_stereo {
                "Stereo (L+R channels)"
            } else {
                "Centered mono (input channel)"
            }
        );
    }

    fn recordings_dir(&self) -> PathBuf {
        if let Some(project_dir) = self.project.path.as_ref().and_then(|p| p.parent()) {
            return project_dir.join("recordings");
        }
        let mut dir = self.settings.export.saved.directory.clone();
        if let Ok(rest) = dir.strip_prefix("~")
            && let Some(home) = dirs::home_dir()
        {
            dir = home.join(rest);
        }
        dir.join("recordings")
    }

    fn resolve_audio_record_track(&mut self, requested: Option<usize>) -> Option<usize> {
        if self.tracks.is_empty() {
            self.edit_track_structure(elevate::musical::track::TrackEdit::Insert);
        }
        let candidate = requested.unwrap_or(self.cursor_row);
        if let Some(track) = self.tracks.get(candidate)
            && track.accepts_clips()
            && track.kind != TrackKind::Group
        {
            return Some(candidate);
        }
        self.tracks
            .iter()
            .position(|t| t.kind == TrackKind::Audio && t.accepts_clips())
            .or_else(|| {
                self.tracks
                    .iter()
                    .position(|t| t.accepts_clips() && t.kind != TrackKind::Group)
            })
    }

    pub(in crate::ui) fn toggle_audio_record(&mut self, track_index: Option<usize>) {
        if !self.is_audio_recording() && self.player.as_ref().is_some_and(|p| p.reconnecting()) {
            self.status_message = self.tr("audio.wait_record").into();
            return;
        }
        if self.audio_recorder.is_some() {
            self.finish_audio_recording();
            return;
        }
        if self.midi_capture.is_recording() {
            self.toggle_midi_record();
        }
        let Some(target) = self.resolve_audio_record_track(track_index) else {
            self.status_message = "Select an audio track to record".into();
            return;
        };
        self.cursor_row = target;
        let track = &self.tracks[target];
        let track_id = track.id;
        let track_name = track.name.to_string();
        let safe_name: String = track_name
            .chars()
            .take(128)
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let out_path = self
            .recordings_dir()
            .join(format!("Rec_{safe_name}_{stamp}.wav"));

        let bars = if self.player.is_none() && self.file_playback.is_none() {
            self.metronome.count_in_bars()
        } else {
            0
        };
        let take_loop = self.audio_loop.filter(|_| !self.punch_in_out);
        let start_beat = self.player.as_ref().map_or_else(
            || take_loop.map_or_else(|| self.timeline.edit_beat(), |r| r.0),
            |player| player.beat(),
        );
        let punch_range = self
            .punch_in_out
            .then(|| self.active_punch_range())
            .flatten();
        let punch_waiting =
            punch_range.is_some_and(|(p_start, p_end)| start_beat < p_start || start_beat >= p_end);
        // Preparing the mix can take longer than a block. Keep the input gated until
        // playback has started so preparation time does not become part of pass 1.
        let wait_for_player = take_loop.is_some() && self.player.is_none();
        let capture_now = bars == 0 && !punch_waiting && !wait_for_player;
        let recorder = match AudioRecorder::start(
            &self.settings.audio.saved,
            out_path,
            self.settings.audio.saved.system_audio() || self.audio_record_stereo,
            capture_now,
        ) {
            Ok(rec) => rec,
            Err(error) => {
                self.status_message = format!("Microphone / input: {error}");
                return;
            }
        };
        let mode_label = if recorder.stereo { "Stereo" } else { "Mono" };
        let device_name = recorder.device_name.clone();
        self.audio_recorder = Some(ActiveAudioRecording {
            recorder,
            track_index: target,
            track_id,
            track_name: track_name.clone(),
            start_beat,
            take_loop,
            bpm: self.timeline.tempo.bpm(),
            waiting_count_in: bars > 0 || wait_for_player,
            punch_waiting,
        });
        self.metronome.set_keep_running(true);
        if self.player.is_none() && self.file_playback.is_none() {
            self.publish_track_fx();
            self.pattern_loop_beats = None;
            self.stop_instrument();
            self.request_file_playback_with_count_in(start_beat, bars);
            if self.audio_recorder.is_none() {
                return; // Keep the preparation error visible.
            }
        }
        self.status_message = if bars > 0 {
            format!("🎙 Count-in ({bars} bars) on \"{track_name}\" · {device_name} ({mode_label})…")
        } else {
            format!(
                "🎙 Recording audio on \"{track_name}\" · {device_name} ({mode_label}) · press 🎙 or ■ to save"
            )
        };
    }

    pub(super) fn cancel_waiting_audio_recording(&mut self) {
        // A gated recorder cannot start if its backing player never starts.
        // Do not interrupt live input already being written to disk.
        if self.player.is_none()
            && self.file_playback.is_none()
            && self
                .audio_recorder
                .as_ref()
                .is_some_and(|r| r.waiting_count_in)
        {
            self.finish_audio_recording();
        }
    }

    pub(in crate::ui) fn on_count_in_finished_for_audio(&mut self, beat: f64) {
        let punch_range = self
            .punch_in_out
            .then(|| self.active_punch_range())
            .flatten();
        if let Some(active) = &mut self.audio_recorder
            && active.waiting_count_in
        {
            active.waiting_count_in = false;
            let waiting_punch =
                punch_range.is_some_and(|(p_start, p_end)| beat < p_start || beat >= p_end);
            active.punch_waiting = waiting_punch;
            active.start_beat = active.take_loop.map_or(beat, |r| r.0);
            active.recorder.set_capturing(!waiting_punch);
            let mode_label = if active.recorder.stereo {
                "Stereo"
            } else {
                "Mono"
            };
            self.status_message = if waiting_punch {
                format!(
                    "🎙 Pre-roll to Punch-In on \"{}\" ({mode_label})…",
                    active.track_name
                )
            } else {
                format!(
                    "🎙 Recording audio on \"{}\" ({mode_label}) · press 🎙 or ■ to save",
                    active.track_name
                )
            };
        }
    }

    pub(in crate::ui) fn poll_audio_recording(&mut self) {
        self.sync_input_monitor();
        let punch_range = self
            .punch_in_out
            .then(|| self.active_punch_range())
            .flatten();
        let play_beat = self.player.as_ref().map(|p| (p.beat(), p.is_counting_in()));
        let mut finish_punch = false;
        if let Some(active) = &mut self.audio_recorder {
            if active.recorder.failed() || active.recorder.stalled(std::time::Instant::now()) {
                self.finish_audio_recording();
                self.status_message = format!("Recording interrupted · {}", self.status_message);
                return;
            }
            if let (Some((p_start, p_end)), Some((beat, counting_in))) = (punch_range, play_beat)
                && !counting_in
                && !active.waiting_count_in
            {
                if active.punch_waiting && beat >= p_start && beat < p_end {
                    active.punch_waiting = false;
                    active.start_beat = beat;
                    active.recorder.set_capturing(true);
                    self.status_message = format!("🎙 Punch-In on \"{}\"", active.track_name);
                } else if !active.punch_waiting && beat >= p_end {
                    finish_punch = true;
                }
            }
        }
        if finish_punch {
            self.finish_audio_recording();
            self.status_message = format!("Punch-Out · {}", self.status_message);
        }
    }

    pub(in crate::ui) fn finish_audio_recording(&mut self) {
        let Some(active) = self.audio_recorder.take() else {
            return;
        };
        self.metronome
            .set_keep_running(self.midi_capture.is_recording());
        self.metronome.clear_count_in();
        let take = match active.recorder.finish() {
            Ok(take) => take,
            Err(error) => {
                self.status_message = format!("Error saving recording: {error}");
                return;
            }
        };
        if take.frames == 0 {
            self.status_message = "Audio recording stopped (no audio captured)".into();
            return;
        }
        let decoded = match AudioFile::decode(&take.path) {
            Ok(file)
                if file.frames.len() as u64 == take.frames
                    && file.sample_rate == take.sample_rate =>
            {
                Arc::new(file)
            }
            Ok(_) => {
                self.status_message = self
                    .tr_fmt(
                        "audio.take_mismatch",
                        &[("file", &take.path.display().to_string())],
                    )
                    .to_string();
                return;
            }
            Err(error) => {
                self.status_message = format!("Cannot decode {} · {error}", take.path.display());
                return;
            }
        };
        let Some(track_index) = self.tracks.iter().position(|t| t.id == active.track_id) else {
            self.status_message = self
                .tr_fmt(
                    "audio.take_orphan",
                    &[("file", &take.path.display().to_string())],
                )
                .to_string();
            return;
        };
        let name = take
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Recording")
            .to_string();
        let id = elevate::musical::clip::ClipId::fresh();
        let mut clip = AudioClip {
            processing: Default::default(),
            id,
            name: name.clone(),
            file: decoded,
            source_path_override: None,
            track: track_index,
            start_beat: active.start_beat,
            props: elevate::musical::clip::ClipProps::default(),
            trim_start: 0.0,
            trim_len: None,
        };
        if let Some((a, b)) = active
            .take_loop
            .filter(|r| Some(*r) == self.audio_loop && self.timeline.tempo.bpm() == active.bpm)
            && take.dropped_frames == 0
            && take.device_xruns == 0
            && take.damaged_frames == 0
            && !take.at_limit
            && !take.interrupted
            && let Some(takes) = elevate::musical::takes::Takes::new(
                (b - a) * 60. / active.bpm,
                take.frames as f64 / f64::from(take.sample_rate),
                (active.start_beat - a) * 60. / active.bpm,
            )
            && let Some(index) = takes.last_complete()
        {
            clip.start_beat = a;
            self.timeline.clear_pointer_selection();
            clip.props.takes = Some(takes);
            clip.trim_start = takes.start(index);
            clip.trim_len = Some(takes.period);
        }
        self.timeline.insert_audio_clip(clip);
        self.timeline.selected_midi.clear();
        self.timeline.selected_audio = vec![id];
        self.timeline.focused_audio = Some(id);
        self.publish_clip_edit();
        self.refresh_project_dirty();
        self.commit_history_now("Record audio");
        let secs = take.frames as f64 / f64::from(take.sample_rate);
        let mode = if take.stereo { "Stereo" } else { "Mono" };
        let mut drop_note = String::new();
        for (count, key) in [
            (take.dropped_frames, "audio.take_gaps"),
            (take.damaged_frames, "audio.take_invalid"),
            (take.full_scale_frames, "audio.take_fullscale"),
            (u64::from(take.device_xruns), "audio.take_xruns"),
        ] {
            if count > 0 {
                drop_note.push_str(" · ⚠ ");
                drop_note.push_str(&self.tr(key).replace("{n}", &count.to_string()));
            }
        }
        if take.at_limit {
            drop_note.push_str(" · ");
            drop_note.push_str(&self.tr("audio.take_limit"));
        }
        self.status_message = format!(
            "🎙 Clip recorded on \"{}\": {name} ({secs:.1}s · {} Hz · {mode}{drop_note})",
            active.track_name, take.sample_rate
        );
    }

    pub(in crate::ui) fn live_audio_record_preview(
        &self,
    ) -> Option<crate::ui::timeline::LiveRecordPreview> {
        let active = self.audio_recorder.as_ref()?;
        let track = self
            .tracks
            .iter()
            .position(|t| t.id == active.track_id)
            .unwrap_or(active.track_index);
        let secs = active.recorder.captured_seconds();
        let captured_beats = secs * (self.timeline.tempo.bpm() / 60.0);
        let current_beat = self
            .timeline
            .playhead
            .unwrap_or(active.start_beat + captured_beats)
            .max(active.start_beat + captured_beats);
        let (start_beat, current_beat) = match active.take_loop {
            Some((a, b)) if b > a && active.start_beat + captured_beats >= b => (
                a,
                a + (active.start_beat + captured_beats - a).rem_euclid(b - a),
            ),
            _ => (active.start_beat, current_beat),
        };
        Some(crate::ui::timeline::LiveRecordPreview {
            track,
            start_beat,
            end_beat: current_beat,
            peak: active.recorder.peak(),
            counting_in: active.waiting_count_in,
        })
    }
}
