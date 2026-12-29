use crate::{instruments::sampler::SAMPLER_ID, ui::DawApp};
use elevate::musical::{midi::MidiMessage, model::InstrumentId};
impl DawApp {
    pub(in crate::ui) fn is_sampler_id(&self, id: InstrumentId) -> bool {
        id == self.active_sampler_id || self.sampler_instances.contains_key(&id)
    }
    pub(in crate::ui) fn activate_sampler(&mut self, id: InstrumentId) {
        if id == self.active_sampler_id {
            return;
        }
        let Some(next) = self.sampler_instances.remove(&id) else {
            return;
        };
        self.sampler_ui.drums.clear();
        let previous = std::mem::replace(&mut self.sampler, next);
        self.sampler_instances
            .insert(self.active_sampler_id, previous);
        self.active_sampler_id = id;
    }
    pub(in crate::ui) fn sampler_snapshot(
        &self,
        id: InstrumentId,
    ) -> Result<crate::audio::sampler::SamplerSnapshot, String> {
        if id == self.active_sampler_id {
            self.sampler.snapshot()
        } else {
            self.sampler_instances
                .get(&id)
                .ok_or("Sampler has no instance")?
                .snapshot()
        }
    }
    pub(in crate::ui) fn active_instrument_id(&self) -> InstrumentId {
        if self.vst_selected() {
            return self.tracks[self.cursor_row]
                .instrument
                .unwrap_or(self.vst.id);
        }
        if self.sampler_selected() {
            return self.tracks[self.cursor_row]
                .instrument
                .unwrap_or(SAMPLER_ID);
        }
        if self.synth_selected() {
            self.tracks[self.cursor_row]
                .instrument
                .unwrap_or(self.active_synth_id)
        } else {
            self.instrument.id()
        }
    }
    pub(in crate::ui) fn active_instrument_name(&self) -> &str {
        if self.vst_selected() {
            return self.vst_name(
                self.tracks[self.cursor_row]
                    .instrument
                    .unwrap_or(self.vst.id),
            );
        }
        if self.sampler_selected() {
            return self.sampler.name();
        }
        if self.synth_selected() {
            self.synth.name()
        } else {
            self.instrument.active_name()
        }
    }
    pub(in crate::ui) fn sampler_track(&self) -> Option<usize> {
        self.tracks
            .iter()
            .position(|t| t.instrument == Some(self.active_sampler_id))
    }
    pub(in crate::ui) fn sampler_gain(&self, track: usize) -> f32 {
        let clip = if self.sampler.clip_playing() {
            self.timeline
                .midi_clip
                .as_ref()
                .filter(|c| c.track == track)
                .map_or(1., |c| c.props.gain_linear())
        } else {
            1.
        };
        self.track_gain(track) * clip
    }
    pub(super) fn press_sampler_key(&mut self, note: u8, velocity: u8) {
        self.release_mouse_note();
        let held = self.sampler.held(note)
            || self
                .audio_feedback
                .has_silent_note(self.active_sampler_id, note);
        if held && !self.sampler.params.retriggers_held_key() {
            return;
        }
        self.follow_played_key(false, note);
        self.sample_note_on(note, velocity);
        // A mouse-up must never release a physical key that was already down.
        if !held
            && (self.sampler.held(note)
                || self
                    .audio_feedback
                    .has_silent_note(self.active_sampler_id, note))
        {
            self.sampler.mouse = Some(note);
        }
    }

    pub(in crate::ui) fn sample_note_on(&mut self, note: u8, velocity: u8) {
        self.sampler_midi_to(
            self.active_sampler_id,
            MidiMessage::NoteOn { note, velocity },
        );
    }

    pub(in crate::ui) fn sampler_midi_to(&mut self, id: InstrumentId, message: MidiMessage) {
        let shared = self.player.as_ref().filter(|p| p.has_instrument(id));
        let message = match message {
            MidiMessage::NoteOn { note, velocity: 0 } => MidiMessage::NoteOff { note },
            m => m,
        };
        let mix = if shared.is_none() && matches!(message, MidiMessage::NoteOn { .. }) {
            self.tracks
                .iter()
                .position(|t| t.instrument == Some(id))
                .map(|t| (self.track_gain(t), self.track_pan(t), self.track_fx_gain(t)))
        } else {
            None
        };
        let sampler = if id == self.active_sampler_id {
            &mut self.sampler
        } else if let Some(sampler) = self.sampler_instances.get_mut(&id) {
            sampler
        } else {
            return;
        };
        match message {
            MidiMessage::NoteOn { note, velocity } => {
                if let Some(player) = shared {
                    if !sampler.note_on_shared(note, velocity) {
                        return;
                    }
                    if !player.send_live_midi(id, message) {
                        sampler.note_off_shared(note);
                        self.status_message = "Play MIDI queue is full; play the note again".into();
                        return;
                    }
                    sampler.replace_standalone_tail(note);
                } else if let Some((gain, pan, fx)) = mix {
                    if (sampler.held(note) && !sampler.params.retriggers_held_key())
                        || self.audio_feedback.has_silent_note(id, note)
                    {
                        return;
                    }
                    if !sampler.ready() {
                        self.status_message = "Load a sample before playing · MIDI captured".into();
                        self.audio_feedback.insert_silent_note(id, note);
                    } else {
                        match sampler.start(gain, self.utility.clone(), pan, fx) {
                            Ok(()) => {
                                // Stop lets instrument tails ring in the retiring mix.
                                // A fresh mono attack owns this sampler in both streams.
                                if sampler.replaces_tail(note)
                                    && let Some(tail) = &self.tail_player
                                {
                                    tail.send_live_midi(id, MidiMessage::AllNotesOff);
                                }
                                sampler.note_on(note, velocity);
                                self.clear_audio_output_error();
                            }
                            Err(e) => {
                                self.report_audio_output_error(e);
                                self.audio_feedback.insert_silent_note(id, note);
                            }
                        }
                    }
                } else {
                    return;
                }
                self.record_instrument_midi(id, message);
            }
            MidiMessage::NoteOff { note } => {
                self.audio_feedback.take_silent_note(id, note);
                if let Some(player) = shared {
                    player.send_live_midi(id, message);
                    sampler.note_off_shared(note);
                } else {
                    sampler.note_off(note);
                }
                self.record_instrument_midi(id, message);
            }
            MidiMessage::AllNotesOff => {
                if let Some(player) = shared {
                    player.send_live_midi(id, message);
                }
                sampler.all_off();
                self.record_instrument_midi(id, message);
            }
            MidiMessage::ControlChange { .. } | MidiMessage::PitchBend { .. } => {
                sampler.controller(message, shared.is_some());
                if let Some(player) = shared {
                    player.send_live_midi(id, message);
                }
            }
            MidiMessage::ProgramChange { .. } => {}
        }
    }
    pub(in crate::ui) fn handoff_samplers(&mut self, player: &crate::audio::Player) {
        for (id, sampler) in std::iter::once((self.active_sampler_id, &mut self.sampler))
            .chain(self.sampler_instances.iter_mut().map(|(&id, s)| (id, s)))
        {
            if player.has_instrument(id) {
                for message in sampler.handoff_live_midi() {
                    player.send_live_midi(id, message);
                }
            }
        }
    }

    pub(in crate::ui) fn play_sampler_clip(
        &mut self,
        clip: &elevate::musical::clip::MidiClip,
        start: f64,
    ) {
        self.instrument.stop();
        for piano in self.piano_instances.values_mut() {
            piano.stop();
        }
        let gain = self.track_gain(clip.track) * clip.props.gain_linear();
        let result = self
            .sampler
            .start(
                gain,
                self.utility.clone(),
                self.track_pan(clip.track),
                self.track_fx_gain(clip.track),
            )
            .and_then(|_| {
                self.sampler
                    .play_clip(clip, start, self.timeline.tempo.bpm())
            });
        match result {
            Ok(()) => {
                self.timeline.playhead = Some(start);
                self.status_message = format!("▶ {} → Hay Sampler", clip.name);
            }
            Err(e) => self.status_message = e,
        }
    }
}
