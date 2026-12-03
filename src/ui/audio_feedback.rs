//! Estado y retroalimentación de salida de audio y captura MIDI silenciosa.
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
        || message.starts_with("No se pudo")
        || message.starts_with("La salida")
        || message.starts_with("Salida de audio")
        || message.starts_with("Error")
        || message.starts_with("El instrumento VST3")
        || message.contains("salida VST3 fallida")
        || message.starts_with("No hay salida")
        || message.starts_with("Interfaz desconectada")
        || message.starts_with("La pista del instrumento")
        || message.starts_with("Sin instrumento en la pista")
        || message.starts_with("VST3 sin cargar")
        || message.starts_with("Carga un sample")
        || message.starts_with("Tejer: demasiadas notas")
        || message.starts_with("Tejer: la regla")
        || message.starts_with("La cola MIDI")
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
        self.status_message = format!("⚠ Sin salida de audio: {error} · Configúrala en Ajustes");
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

    /// Captura notas tocadas aunque no haya instrumento asignado en la pista o la ruta esté vacía.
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
                "Sin instrumento en la pista · MIDI capturado ({} · {count} notas) — añade uno en [+]",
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
        let now = self.now_ns();
        let bpm = self.timeline.tempo.bpm();
        let note_on = matches!(message, MidiMessage::NoteOn { velocity, .. } if velocity > 0);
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
            } else if matches!(
                message,
                MidiMessage::ControlChange { .. } | MidiMessage::PitchBend { .. }
            ) {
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
        capture.record(message, now, bpm);
    }

    pub(in crate::ui) fn should_capture_unrouted_notes(&self) -> bool {
        self.midi_server.active_target() != Some(MidiTarget::Sequencer)
            && self.midi_server.active_targets().is_empty()
    }

    pub(in crate::ui) fn render_audio_error_banner(&self, cx: &mut Context<Self>) -> Option<Div> {
        let error = self.audio_feedback.visible_banner_error()?;
        let ds = &self.ds;
        let detail: SharedString = format!(
            "Interfaz de audio sin salida: {error} — Play no sonará hasta elegir una interfaz válida, pero tus notas MIDI se siguen capturando."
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
                                .child("Configurar audio…")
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

        feedback.set_error("No hay salida predeterminada".into());
        assert_eq!(
            feedback.visible_banner_error(),
            Some("No hay salida predeterminada")
        );

        feedback.dismiss_banner();
        assert_eq!(feedback.visible_banner_error(), None);
        assert!(feedback.output_error.is_some());

        // Un nuevo fallo vuelve a mostrar el aviso al usuario.
        feedback.set_error("Interfaz desconectada".into());
        assert_eq!(
            feedback.visible_banner_error(),
            Some("Interfaz desconectada")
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
            status_color(&ds, "⚠ Sin salida de audio: PipeWire no respondió"),
            ds.warning
        );
        assert_eq!(
            status_color(&ds, "Salida de audio: No hay salida predeterminada"),
            ds.warning
        );
        assert_eq!(
            status_color(&ds, "Sin instrumento en la pista · MIDI capturado"),
            ds.warning
        );
        assert_eq!(status_color(&ds, "Note On C4 · Hay Piano"), ds.success);
    }
}
