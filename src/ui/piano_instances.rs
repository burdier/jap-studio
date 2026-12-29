//! Hay Piano instances keyed by InstrumentId; the view edits the active instance.
use super::DawApp;
use crate::instruments::Piano;
use elevate::musical::{
    controller::DEFAULT_VELOCITY,
    midi::{MidiMessage, MidiTarget, RoutedMidi},
    model::InstrumentId,
};
use std::collections::HashMap;

fn piano_mut<'a>(
    active: &'a mut Piano,
    others: &'a mut HashMap<InstrumentId, Piano>,
    id: InstrumentId,
) -> Option<&'a mut Piano> {
    if id == active.id() {
        Some(active)
    } else {
        others.get_mut(&id)
    }
}

fn prepare_midi_pianos(
    active: &mut Piano,
    others: &mut HashMap<InstrumentId, Piano>,
    targets: impl IntoIterator<Item = MidiTarget>,
) {
    for target in targets {
        if let MidiTarget::Instrument(id) = target
            && let Some(piano) = piano_mut(active, others, id)
            && piano.is_coopiano()
        {
            piano.request_resources();
        }
    }
}

fn piano_key_press(piano: &mut Piano, note: u8) -> Option<RoutedMidi> {
    // If a controller already owns this pitch, mouse-up must not end it.
    if note > 127 || piano.held(note) {
        return None;
    }
    piano.set_mouse_note(Some(note));
    Some(RoutedMidi {
        target: MidiTarget::Instrument(piano.id()),
        message: MidiMessage::NoteOn {
            note,
            velocity: DEFAULT_VELOCITY,
        },
    })
}

impl DawApp {
    pub(super) fn silence_choppin(&mut self, id: InstrumentId) {
        if let Some(piano) = piano_mut(&mut self.instrument, &mut self.piano_instances, id) {
            piano.all_notes_off();
        }
        for player in self.player.iter().chain(&self.tail_player) {
            player.send_live_midi(id, MidiMessage::AllNotesOff);
        }
    }

    pub(super) fn route_piano_pedal(&mut self, cc: u8, value: u8) {
        let id = self.instrument.id();
        let send = |cc, value| {
            if let Some(player) = &self.player
                && player.has_instrument(id)
            {
                player.send_live_midi(id, MidiMessage::ControlChange { cc, value });
            }
        };
        if cc == 121 {
            send(cc, value);
            for pedal in elevate::musical::midi::PIANO_PEDALS {
                let depth = self.instrument.live_pedal(pedal, 0);
                send(pedal, depth);
            }
        } else {
            let depth = self.instrument.live_pedal(cc, value);
            send(cc, depth);
        }
    }

    pub(super) fn press_piano_key(&mut self, id: InstrumentId, note: u8) {
        self.release_mouse_note();
        // A docked or detached piano may remain open while another track is selected.
        let Some(event) = piano_mut(&mut self.instrument, &mut self.piano_instances, id)
            .and_then(|piano| piano_key_press(piano, note))
        else {
            return;
        };
        self.follow_played_key(false, note);
        self.dispatch_routed_midi([event]);
    }

    /// Keep polling until all outstanding jobs have returned, even when the
    /// editor has switched to another instrument since the first key press.
    pub(super) fn poll_piano_resources(&mut self, cx: &mut gpui::Context<Self>) -> bool {
        if !self.tracks.is_empty() && !self.transport_active() {
            let roll = self
                .timeline
                .midi_clip
                .as_ref()
                .filter(|_| self.piano_roll.open)
                .and_then(|clip| self.tracks.get(clip.track)?.instrument)
                .map(MidiTarget::Instrument);
            prepare_midi_pianos(
                &mut self.instrument,
                &mut self.piano_instances,
                self.midi_server
                    .active_targets()
                    .iter()
                    .copied()
                    .chain(roll),
            );
        }
        let mut loading = false;
        let mut reroute = false;
        let mut resumed = false;
        let mut failed = None;
        for piano in std::iter::once(&mut self.instrument).chain(self.piano_instances.values_mut())
        {
            let result = piano.poll_resources();
            loading |= piano.loading();
            let Some(result) = result else { continue };
            cx.notify();
            let id = piano.id();
            let shared = self
                .player
                .as_ref()
                .is_some_and(|player| player.has_instrument(id));
            match result {
                Ok(()) => {
                    reroute |= shared;
                    resumed |= piano.is_running();
                    self.status_message = format!("{} · ready", piano.active_name());
                }
                Err((error, notes)) => {
                    if !notes.is_empty() {
                        for note in notes {
                            self.audio_feedback.insert_silent_note(id, note);
                        }
                        failed = Some(format!("{}: {error}", piano.active_name()));
                    } else if !shared {
                        self.status_message = format!("Piano: {error}");
                    }
                }
            }
        }
        if reroute {
            self.publish_routing_edit();
        }
        if let Some(error) = failed {
            self.report_audio_output_error(error);
        } else if resumed {
            self.clear_audio_output_error();
        }
        loading
    }

    pub(in crate::ui) fn choose_choppin_preset(
        &mut self,
        preset: crate::instruments::piano::ChoppinPreset,
    ) {
        if self.instrument.set_choppin_preset(preset) {
            // The existing loader replaces the arrangement voice only when ready.
            self.instrument.request_resources();
            self.track_revision = self.track_revision.wrapping_add(1);
            self.refresh_project_dirty();
            self.status_message = format!("Choppin · {}", preset.name());
        }
    }

    pub(in crate::ui) fn is_piano_id(&self, id: InstrumentId) -> bool {
        id == self.instrument.id() || self.piano_instances.contains_key(&id)
    }

    pub(in crate::ui) fn is_coopiano_id(&self, id: InstrumentId) -> bool {
        if id == self.instrument.id() {
            self.instrument.is_coopiano()
        } else {
            self.piano_instances
                .get(&id)
                .is_some_and(Piano::is_coopiano)
        }
    }

    pub(in crate::ui) fn activate_piano(&mut self, id: InstrumentId) {
        if id == self.instrument.id() {
            return;
        }
        let Some(next) = self.piano_instances.remove(&id) else {
            return;
        };
        let previous = std::mem::replace(&mut self.instrument, next);
        self.piano_instances.insert(previous.id(), previous);
    }

    pub(in crate::ui) fn piano_snapshot(
        &self,
        id: InstrumentId,
    ) -> Result<crate::audio::piano::PianoSnapshot, String> {
        if id == self.instrument.id() {
            self.instrument.export_snapshot()
        } else {
            self.piano_instances
                .get(&id)
                .ok_or("Piano has no instance")?
                .export_snapshot()
        }
    }

    pub(in crate::ui) fn assign_piano_instance(&mut self, track: usize) -> InstrumentId {
        let id = self.tracks[track]
            .instrument
            .filter(|id| self.is_piano_id(*id))
            .unwrap_or_else(|| {
                if self
                    .tracks
                    .iter()
                    .any(|t| t.instrument == Some(self.instrument.id()))
                {
                    InstrumentId::fresh()
                } else {
                    self.instrument.id()
                }
            });
        if !self.is_piano_id(id) {
            let mut piano = Piano::new_with_id(id);
            piano.configure_audio(self.settings.audio.saved.clone());
            self.piano_instances.insert(id, piano);
        }
        self.tracks[track].instrument = Some(id);
        id
    }

    pub(in crate::ui) fn add_piano(&mut self, track: usize) {
        self.assign_piano_model(track, false);
    }
    pub(in crate::ui) fn add_coopiano(&mut self, track: usize) {
        self.assign_piano_model(track, true);
    }
    fn assign_piano_model(&mut self, track: usize, model: bool) {
        let id = self.assign_piano_instance(track);
        self.detach_non_drum_clip_targets();
        self.activate_piano(id);
        self.instrument.set_coopiano(model);
        self.instrument.request_resources();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.mix_vst();
        self.cursor_row = track;
        self.open_track_instrument(self.tracks[track].id);
        self.sync_midi_focus();
        self.publish_routing_edit();
        self.status_message = format!(
            "{} assigned to {}",
            self.instrument.active_name(),
            self.tracks[track].name
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piano_panel_keeps_mouse_ownership_when_a_different_track_is_selected() {
        let mut selected = Piano::new();
        let panel_id = InstrumentId(114);
        let mut others = HashMap::from([(panel_id, Piano::new_with_id(panel_id))]);
        let panel = piano_mut(&mut selected, &mut others, panel_id).unwrap();
        let event = piano_key_press(panel, 67).unwrap();
        assert_eq!(event.target, MidiTarget::Instrument(panel_id));
        assert_eq!(panel.take_mouse_note(), Some(67));
        assert!(panel.note_on_shared(67, 86));
        assert!(piano_key_press(panel, 67).is_none());
        assert!(panel.take_mouse_note().is_none());
        assert!(panel.held(67));
        assert!(selected.take_mouse_note().is_none());
    }

    #[test]
    fn focused_secondary_choppin_prepares_without_opening_the_editor() {
        let mut active = Piano::new();
        let id = InstrumentId(115);
        let mut armed = Piano::new_with_id(id);
        armed.configure_audio(crate::audio::device::AudioConfig {
            host: Some("missing-test-backend".into()),
            ..Default::default()
        });
        let mut others = HashMap::from([(id, armed)]);
        prepare_midi_pianos(&mut active, &mut others, [MidiTarget::Instrument(id)]);
        assert!(!active.loading());
        assert!(others[&id].loading());
        assert_eq!(active.id(), InstrumentId(1));
    }
}
