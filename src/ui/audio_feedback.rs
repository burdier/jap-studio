//! Audio output feedback state and silent MIDI capture.
use super::{DawApp, DesignSystem};
use elevate::musical::{
    midi::{MidiMessage, MidiTarget},
    model::InstrumentId,
    pitch::note_name,
    track::TrackId,
};
use gpui::{
    AppContext, Context, Div, FontWeight, MouseButton, SharedString, Task,
    component::tooltip::Tooltip, div, prelude::*, px, rgb, rgba,
};
use std::collections::HashSet;

#[derive(Default)]
pub(in crate::ui) struct AudioFeedback {
    pub last_incident: Option<crate::audio::safety::Incident>,
    pub output_error: Option<String>,
    pub banner_dismissed: bool,
    pub validation_task: Option<Task<()>>,
    silent_held: HashSet<(InstrumentId, u8)>,
}

impl AudioFeedback {
    pub fn set_error(&mut self, error: String) {
        self.output_error = Some(error);
        self.banner_dismissed = false;
    }

    pub fn clear_error(&mut self) {
        self.output_error = None;
        self.banner_dismissed = false;
    }

    pub fn dismiss_banner(&mut self) {
        self.banner_dismissed = true;
    }

    pub fn visible_banner_error(&self) -> Option<&str> {
        if self.banner_dismissed {
            None
        } else {
            self.output_error.as_deref()
        }
    }

    pub fn has_silent_note(&self, id: InstrumentId, note: u8) -> bool {
        self.silent_held.contains(&(id, note))
    }

    pub fn insert_silent_note(&mut self, id: InstrumentId, note: u8) -> bool {
        self.silent_held.insert((id, note))
    }

    pub fn take_silent_note(&mut self, id: InstrumentId, note: u8) -> bool {
        self.silent_held.remove(&(id, note))
    }

    pub fn clear_silent_notes(&mut self) {
        self.silent_held.clear();
    }
}

pub(in crate::ui) fn is_alert_status(message: &str) -> bool {
    message.starts_with('⚠')
        || message.starts_with("Could not")
        || message.starts_with("The audio output")
        || message.starts_with("Audio output")
        || message.starts_with("Error")
        || message.starts_with("The VST3 instrument")
        || message.contains("VST3 output failed")
        || message.starts_with("No audio output")
        || message.starts_with("Audio interface disconnected")
        || message.starts_with("The instrument track")
        || message.starts_with("No instrument on track")
        || message.starts_with("VST3 not loaded")
        || message.starts_with("Load a sample")
        || message.starts_with("Weave: too many")
        || message.starts_with("Weave: the rule")
        || message.starts_with("The MIDI queue")
        || message.starts_with("Hay Synth:")
}

pub(in crate::ui) fn status_color(ds: &DesignSystem, message: &str) -> u32 {
    if is_alert_status(message) {
        ds.warning
    } else {
        ds.success
    }
}

impl DawApp {
    pub(in crate::ui) fn report_audio_output_error(&mut self, error: String) {
        let error = error.trim().to_string();
        if error.is_empty() {
            return;
        }
        self.audio_feedback.set_error(error.clone());
        self.status_message = format!("⚠ No audio output: {error} · Configure it in Settings");
    }

    pub(in crate::ui) fn clear_audio_output_error(&mut self) {
        self.audio_feedback.clear_error();
    }

    pub(in crate::ui) fn probe_startup_audio_output(&mut self, cx: &mut Context<Self>) {
        let config = self.settings.audio.saved.clone();
        let work = cx.background_spawn(async move { config.validate() });
        self.audio_feedback.validation_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.audio_feedback.validation_task = None;
                match result {
                    Ok(_) => this.clear_audio_output_error(),
                    Err(error) => this.report_audio_output_error(error),
                }
                cx.notify();
            });
        }));
    }

    /// Captures played notes even when no instrument is assigned to the track or routing is empty.
    pub(in crate::ui) fn record_unrouted_midi(&mut self, message: MidiMessage) {
        if !matches!(
            message,
            MidiMessage::NoteOn { .. } | MidiMessage::NoteOff { .. } | MidiMessage::AllNotesOff
        ) {
            return;
        }
        let track = self.tracks.get(self.cursor_row);
        let instrument_id = track
            .and_then(|t| t.instrument)
            .unwrap_or_else(|| self.active_instrument_id());
        let track_id = track.map(|t| t.id);
        self.record_midi_to_source(instrument_id, track_id, message);
        if let MidiMessage::NoteOn { note, velocity } = message
            && velocity > 0
            && self.audio_feedback.output_error.is_none()
        {
            let count = self.midi_capture.note_count();
            self.status_message = format!(
                "No instrument on track · MIDI captured ({} · {count} notes) — add one via [+]",
                note_name(note),
            );
        }
    }

    pub(in crate::ui) fn record_midi_to_source(
        &mut self,
        id: InstrumentId,
        explicit_track: Option<TrackId>,
        message: MidiMessage,
    ) {
        let note_on = matches!(message, MidiMessage::NoteOn { velocity, .. } if velocity > 0);
        let control = matches!(
            message,
            MidiMessage::ControlChange { .. } | MidiMessage::PitchBend { .. }
        );
        self.capture_midi_event(id, explicit_track, note_on, control, |capture, now, bpm| {
            capture.record(message, now, bpm)
        });
    }

    pub(in crate::ui) fn capture_midi_event(
        &mut self,
        id: InstrumentId,
        explicit_track: Option<TrackId>,
        note_on: bool,
        control: bool,
        write: impl FnOnce(&mut elevate::musical::clip::MidiCapture, u64, f64),
    ) {
        if self.midi_preroll_active() {
            return;
        }
        let now = self.now_ns();
        let bpm = self.timeline.tempo.bpm();
        let anchor = self
            .player
            .as_ref()
            .filter(|player| note_on && !player.is_counting_in())
            .map(|player| {
                let lag = (self.session_epoch.elapsed().as_nanos() as u64).saturating_sub(now);
                (player.beat() - lag as f64 / 1_000_000_000.0 * (bpm / 60.0)).max(0.0)
            })
            .or_else(|| {
                note_on
                    .then(|| self.file_playback.as_ref().map(|pending| pending.beat))
                    .flatten()
            });
        if self.midi_capture.is_recording()
            && self.punch_in_out
            && let Some((p_start, p_end)) = self.active_punch_range()
            && let Some(beat) = anchor.or_else(|| self.player.as_ref().map(|p| p.beat()))
            && (beat < p_start || beat >= p_end)
        {
            return;
        }
        let capture = if self.midi_capture.is_recording() {
            &mut self.midi_capture
        } else {
            let track_id = explicit_track.or_else(|| {
                self.tracks
                    .iter()
                    .find(|track| track.instrument == Some(id))
                    .map(|track| track.id)
            });
            let source = (id, track_id);
            if !self.midi_capture_is_mpc && self.midi_capture_source == Some(source) {
                &mut self.midi_capture
            } else if note_on {
                self.midi_capture_is_mpc = false;
                let next = self.other_midi_captures.remove(&source).unwrap_or_default();
                let previous = std::mem::replace(&mut self.midi_capture, next);
                if let Some(previous_source) = self.midi_capture_source.replace(source) {
                    self.other_midi_captures.insert(previous_source, previous);
                }
                &mut self.midi_capture
            } else if control {
                if self.midi_capture_source.is_none() && !self.midi_capture_is_mpc {
                    self.midi_capture_source = Some(source);
                    &mut self.midi_capture
                } else {
                    self.other_midi_captures.entry(source).or_default()
                }
            } else {
                let Some(capture) = self.other_midi_captures.get_mut(&source) else {
                    return;
                };
                capture
            }
        };
        if let Some(beat) = anchor {
            capture.set_transport_anchor(beat, now, bpm);
        }
        write(capture, now, bpm);
    }

    pub(in crate::ui) fn poll_midi_punch(&mut self, beat: f64, counting_in: bool) {
        if !self.midi_capture.is_recording() || !self.punch_in_out || counting_in {
            return;
        }
        let Some((_p_start, p_end)) = self.active_punch_range() else {
            return;
        };
        if beat >= p_end {
            let now = self.now_ns();
            self.midi_capture
                .stop_recording(now, self.timeline.tempo.bpm());
            if self.midi_capture.has_events() {
                self.insert_recorded_midi();
            }
            self.metronome.set_keep_running(self.is_audio_recording());
            self.status_message = "● MIDI Punch-Out saved".into();
        }
    }

    pub(in crate::ui) fn should_capture_unrouted_notes(&self) -> bool {
        self.midi_server.active_target() != Some(MidiTarget::Sequencer)
            && self.midi_server.active_targets().is_empty()
    }

    pub(in crate::ui) fn render_audio_error_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let error = self.audio_feedback.visible_banner_error()?;
        let ds = &self.ds;
        let detail: SharedString = format!(
            "Audio interface has no output: {error} — Playback will be silent until a valid interface is selected, but your MIDI notes are still being captured."
        )
        .into();
        Some(
            div()
                .flex_shrink_0()
                .mb(px(4.))
                .px_3()
                .py(px(6.))
                .rounded(px(ds.radius_md))
                .bg(rgba((ds.warning << 8) | 0x22))
                .border_1()
                .border_color(rgba((ds.warning << 8) | 0x88))
                .flex()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .id("audio-error-detail")
                        .min_w_0()
                        .flex_1()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .text_color(rgb(ds.text))
                        .child(div().flex_shrink_0().text_color(rgb(ds.warning)).child("⚠"))
                        .child(div().min_w_0().truncate().child(detail.clone()))
                        .tooltip(move |window, cx| Tooltip::new(detail.clone()).build(window, cx)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .id("audio-error-configure")
                                .px_2()
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(rgb(ds.warning))
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.bg))
                                .cursor_pointer()
                                .child("Configure audio…")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.open_audio_settings(cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .id("audio-error-dismiss")
                                .px_2()
                                .py(px(3.))
                                .rounded(px(4.))
                                .bg(rgba((ds.text << 8) | 0x16))
                                .text_xs()
                                .text_color(rgb(ds.muted))
                                .cursor_pointer()
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.audio_feedback.dismiss_banner();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_feedback_tracks_error_dismiss_and_clear() {
        let mut feedback = AudioFeedback::default();
        assert_eq!(feedback.visible_banner_error(), None);

        feedback.set_error("No default output device".into());
        assert_eq!(
            feedback.visible_banner_error(),
            Some("No default output device")
        );

        feedback.dismiss_banner();
        assert_eq!(feedback.visible_banner_error(), None);
        assert!(feedback.output_error.is_some());

        // A new failure shows the banner to the user again.
        feedback.set_error("Audio interface disconnected".into());
        assert_eq!(
            feedback.visible_banner_error(),
            Some("Audio interface disconnected")
        );

        feedback.clear_error();
        assert_eq!(feedback.output_error, None);
        assert_eq!(feedback.visible_banner_error(), None);
    }

    #[test]
    fn silent_held_notes_deduplicate_and_release() {
        let mut feedback = AudioFeedback::default();
        let id = InstrumentId(7);
        assert!(feedback.insert_silent_note(id, 60));
        assert!(!feedback.insert_silent_note(id, 60));
        assert!(feedback.has_silent_note(id, 60));
        assert!(feedback.take_silent_note(id, 60));
        assert!(!feedback.take_silent_note(id, 60));
    }

    #[test]
    fn alert_status_detects_audio_and_midi_warnings() {
        let ds = DesignSystem::from_profile("");
        assert_eq!(
            status_color(&ds, "⚠ No audio output: PipeWire did not respond"),
            ds.warning
        );
        assert_eq!(
            status_color(&ds, "Audio output: No default output device"),
            ds.warning
        );
        assert_eq!(
            status_color(&ds, "No instrument on track · MIDI captured"),
            ds.warning
        );
        assert_eq!(status_color(&ds, "Note On C4 · Hay Piano"), ds.success);
    }
}

impl DawApp {
    pub(in crate::ui) fn render_monitor_cutout(&self, cx: &mut Context<Self>) -> Option<Div> {
        use crate::audio::safety::MONITORS;
        let incident = MONITORS.incident()?;
        use crate::audio::safety::{Fault, Source};
        let reason = self.tr(match incident.reason() {
            Fault::Manual => "safety.manual",
            Fault::Peak => "safety.peak",
            Fault::Invalid => "safety.invalid",
            Fault::Growth => "safety.growth",
            Fault::Rails => "safety.rails",
            Fault::Energy => "safety.energy",
            Fault::Offset => "safety.dc",
            Fault::Noise => "safety.noise",
            Fault::Format => "safety.format",
        });
        let route = self.tr(match incident.source() {
            Source::Playback => "safety.playback",
            Source::Instrument => "safety.instrument",
            Source::Drums => "safety.drums",
            Source::Preview => "safety.preview",
            Source::Input => "safety.input",
            Source::Device => "safety.device",
            Source::Manual => "safety.master",
        });
        let detail = format!("{} · {route} · {reason}", self.tr("safety.muted"));
        let ds = &self.ds;
        Some(
            div()
                .flex_shrink_0()
                .mb(px(4.))
                .px_3()
                .py(px(6.))
                .rounded(px(ds.radius_md))
                .bg(rgba((ds.danger << 8) | 0x22))
                .border_1()
                .border_color(rgb(ds.danger))
                .flex()
                .items_center()
                .flex_wrap()
                .gap_2()
                .text_xs()
                .text_color(rgb(ds.text))
                .child(div().font_weight(FontWeight::BOLD).child(detail))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .child(self.tr("safety.explain")),
                )
                .child(
                    super::components::button::chip_option(
                        ds,
                        self.tr("safety.rearm"),
                        false,
                        ds.danger,
                    )
                    .id("rearm-monitor-output")
                    .flex_shrink_0()
                    .text_color(rgb(ds.text))
                    .cursor_pointer()
                    .on_click(cx.listener(move |_, _, _, cx| {
                        MONITORS.rearm(incident);
                        cx.stop_propagation();
                        cx.notify();
                    })),
                ),
        )
    }
}

impl DawApp {
    pub(in crate::ui) fn poll_vst_instrument_faults(&mut self) {
        if self.vst.failed() {
            let name = self.vst.name.clone();
            self.vst.unload();
            self.report_audio_output_error(format!(
                "{name}: VST3 instrument or output failed. Reload from [+]."
            ));
        }
        for vst in self.vst_instances.values_mut() {
            if vst.failed() {
                let name = vst.name.clone();
                vst.unload();
                self.report_audio_output_error(format!(
                    "{name}: VST3 output failed; reload it from [+]"
                ));
                break;
            }
        }
    }
}
