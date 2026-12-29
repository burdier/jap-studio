//! Shared seek/loop actions for the audio mix, callable from UI and commands.
use crate::ui::DawApp;
use elevate::musical::time::PPQ;
impl DawApp {
    pub(in crate::ui) fn poll_playback_output(&mut self) {
        let recording = self.is_any_recording();
        let Some(player) = self.player.as_mut() else {
            return;
        };
        let reconnecting = player.reconnecting();
        if let Err(error) = player.poll_output(!recording) {
            // Finalize an active take using the normal Stop path, even during
            // count-in. A delayed restart would desynchronize the input clock.
            self.finish_playback();
            if recording {
                self.audio_feedback.set_error(error.clone());
                self.status_message = format!("⚠ {error} · {}", self.status_message);
            } else {
                self.report_audio_output_error(error);
            }
        } else if !reconnecting && player.reconnecting() {
            self.status_message = self.tr("audio.reconnecting").into();
        } else if reconnecting && !player.reconnecting() {
            self.clear_audio_output_error();
            self.status_message = self.tr("audio.restored").into();
        }
    }

    pub(in crate::ui) fn seek_audio(&mut self, beat: f64) -> Result<(), String> {
        if !beat.is_finite() || beat < 0. {
            return Err("Seek requires a non-negative position in beats".into());
        }
        if let Some(player) = self.player.as_mut() {
            player.seek(beat)?;
            self.all_notes_off();
        } else if let Some(pending) = &mut self.file_playback {
            pending.beat = beat;
        }
        if beat == 0. {
            self.timeline.go_to_start();
        } else {
            self.timeline.set_edit_beat(beat);
        }
        self.sync_roll_cursor_from_timeline();
        self.status_message = format!("Requested position: {beat:.2} beats");
        Ok(())
    }
    pub(in crate::ui) fn set_audio_loop(
        &mut self,
        range: Option<(f64, f64)>,
    ) -> Result<(), String> {
        if let Some((start, end)) = range {
            if !start.is_finite() || !end.is_finite() || start < 0. || start >= end {
                return Err("Loop requires 0 ≤ start < end (beats)".into());
            }
        }
        if let Some(player) = self.player.as_mut() {
            player.set_loop(range)?;
        }
        if self.audio_loop != range && self.midi_capture.is_recording() {
            self.midi_capture.set_take_loop(None);
        }
        self.audio_loop = range;
        if let Some((start, end)) = range {
            let tick = |beat: f64| (beat * PPQ as f64).round() as i64;
            let (start, end) = (tick(start), tick(end));
            if start < end {
                self.timeline.navigation.loop_region = Some((start, end));
            }
        }
        self.status_message = match range {
            Some((a, b)) => format!("Audio loop: {a:.2}–{b:.2} beats"),
            None => "Audio loop disabled".into(),
        };
        Ok(())
    }
    pub(in crate::ui) fn loop_matches_selection(&self, range: (i64, i64)) -> bool {
        let tick = super::super::timeline::beats_to_ticks;
        self.audio_loop
            .is_some_and(|(a, b)| (tick(a), tick(b)) == range)
    }
    pub(in crate::ui) fn toggle_audio_loop(&mut self) {
        if let Some(range) = self.timeline.time_selection.filter(|(a, b)| b > a) {
            let next = (!self.loop_matches_selection(range))
                .then(|| crate::ui::timeline::loop_beats(range));
            if let Err(e) = self.set_audio_loop(next) {
                self.status_message = e;
            }
            return;
        }
        let range = if self.audio_loop.is_some() {
            None
        } else if let Some(region) = self.timeline.navigation.loop_region {
            Some(crate::ui::timeline::loop_beats(region))
        } else {
            let bpm = self.timeline.tempo.bpm();
            let end = self
                .timeline
                .audio_clips()
                .map(|c| c.end_beat(bpm))
                .chain(
                    self.timeline
                        .midi_clip
                        .iter()
                        .chain(&self.timeline.other_midi_clips)
                        .map(|clip| clip.end_beat()),
                )
                .fold(0_f64, f64::max);
            Some((
                0.,
                if end > 0.0 {
                    end
                } else {
                    self.timeline.meter.beats_per_bar()
                },
            ))
        };
        if let Err(e) = self.set_audio_loop(range) {
            self.status_message = e;
        }
    }
    pub(in crate::ui) fn audio_transport_command(&mut self, command: &str) -> bool {
        let parts: Vec<_> = command.split_whitespace().collect();
        let result = match parts.as_slice() {
            ["transport.seek", beat] => beat
                .parse::<f64>()
                .map_err(|_| "Invalid position".to_string())
                .and_then(|b| self.seek_audio(b)),
            ["transport.seek"] => self.seek_audio(self.timeline.edit_beat()),
            ["transport.loop", "off"] => self.set_audio_loop(None),
            ["transport.loop", start, end] => start
                .parse::<f64>()
                .and_then(|a| end.parse::<f64>().map(|b| (a, b)))
                .map_err(|_| "Invalid range".to_string())
                .and_then(|range| self.set_audio_loop(Some(range))),
            ["transport.loop"] => {
                self.toggle_audio_loop();
                Ok(())
            }
            ["transport.seek", ..] | ["transport.loop", ..] => {
                Err("Usage: transport.seek <beats> · transport.loop <start> <end> | off".into())
            }
            _ => return false,
        };
        if let Err(e) = result {
            self.status_message = e;
        }
        true
    }
}
