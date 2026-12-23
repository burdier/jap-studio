//! Preserve MIDI channel identity for Lab 440. Ordinary instruments still
//! receive one merged release for overlapping equal keys from different ports.
use super::*;
use crate::instruments::synth::Synth;
use elevate::devices::{lab440, synth::SynthEngineKind};
impl DawApp {
    fn lab_receiver(&self, id: InstrumentId) -> Option<&Synth> {
        let synth = if id == self.active_synth_id {
            &self.synth
        } else {
            self.synth_instances.get(&id)?
        };
        (synth.params.engine == SynthEngineKind::Lab440).then_some(synth)
    }
    fn lab_targets(&self, members_only: bool) -> Vec<MidiTarget> {
        self.midi_server
            .active_targets()
            .iter()
            .copied()
            .filter(|target| {
                let MidiTarget::Instrument(id) = *target else {
                    return false;
                };
                self.lab_receiver(id)
                    .is_some_and(|s| !members_only || s.params.get_param(lab440::MPE) >= 0.5)
            })
            .collect()
    }
    pub(super) fn recording_member_control(&self, input: MidiInputEvent) -> bool {
        self.midi_server
            .active_targets()
            .iter()
            .any(|target| match *target {
                MidiTarget::Instrument(id) => self.lab_member_control(input, id),
                MidiTarget::Sequencer => false,
            })
    }

    pub(super) fn lab_member_control(&self, input: MidiInputEvent, id: InstrumentId) -> bool {
        input.channel != 0
            && matches!(
                input.message,
                MidiMessage::PitchBend { .. }
                    | MidiMessage::ControlChange {
                        cc: 6 | 38 | 74 | 100 | 101 | 121,
                        ..
                    }
            )
            && self
                .lab_receiver(id)
                .is_some_and(|s| s.params.get_param(lab440::MPE) >= 0.5)
    }

    fn record_lab_message(&mut self, id: InstrumentId, bytes: [u8; 3]) {
        let Some(synth) = self.lab_receiver(id) else {
            return;
        };
        let mpe = synth.params.get_param(lab440::MPE) >= 0.5;
        if !mpe && !matches!(bytes[0] & 0xf0, 0x80 | 0x90) {
            return;
        }
        let kind = bytes[0] & 0xf0;
        let note = matches!(kind, 0x80 | 0x90);
        if !note
            && !matches!(kind, 0xd0 | 0xa0)
            && (bytes[0] & 15 == 0
                || !(kind == 0xe0
                    || (kind == 0xb0 && matches!(bytes[1], 6 | 38 | 74 | 100 | 101 | 121))))
        {
            return;
        }
        let range = 1. + (95. * synth.params.get_param(lab440::BEND_RANGE)).round();
        self.capture_midi_event(
            id,
            None,
            kind == 0x90 && bytes[2] > 0,
            !note,
            |capture, now, bpm| capture.record_member(bytes, range, now, bpm),
        );
    }

    pub(super) fn lab_pressure(&mut self, bytes: [u8; 3]) {
        for target in self.lab_targets(false) {
            if let MidiTarget::Instrument(id) = target {
                self.send_lab_message(id, bytes);
            }
        }
    }
    pub(super) fn publish_lab_inputs(&mut self, inputs: Vec<MidiInputEvent>) {
        let members = self.lab_targets(true);
        if members.is_empty() {
            let events = self.midi_server.publish_inputs(inputs);
            self.dispatch_routed_midi(events);
            return;
        }
        for input in inputs {
            let routed = self.midi_server.publish_with_members([input], &members);
            if input.message == MidiMessage::AllNotesOff || self.midi_server.capacity_exceeded() {
                self.dispatch_routed_midi(routed);
                for &target in &members {
                    if let MidiTarget::Instrument(id) = target {
                        self.send_lab_message(id, [0xb0, 123, 0]);
                    }
                }
                continue;
            }
            for event in routed {
                let MidiTarget::Instrument(id) = event.target else {
                    self.dispatch_routed_midi([event]);
                    continue;
                };
                if !members.contains(&event.target)
                    || matches!(event.message, MidiMessage::ProgramChange { .. })
                {
                    self.dispatch_routed_midi([event]);
                    continue;
                }
                let ch = input.channel & 15;
                let bytes = match event.message {
                    MidiMessage::NoteOn { note, velocity } => {
                        self.pulse_hilo_branch(id);
                        [0x90 | ch, note, velocity]
                    }
                    MidiMessage::NoteOff { note } => [0x80 | ch, note, 0],
                    // MidiServer merges all pedal holders into one zone sustain.
                    MidiMessage::ControlChange { cc: 64, value } => [0xb0, 64, value],
                    MidiMessage::ControlChange { cc, value } => [0xb0 | ch, cc, value],
                    MidiMessage::PitchBend { bend } => {
                        let x = (i32::from(bend) + 8192).clamp(0, 16383);
                        [0xe0 | ch, (x & 127) as u8, (x >> 7) as u8]
                    }
                    _ => continue,
                };
                self.send_lab_message(id, bytes);
            }
        }
    }

    // Focus changes release by destination and key, independent of channel.
    pub(super) fn release_member_keys(&mut self, id: InstrumentId, note: u8) -> bool {
        let mut released = false;
        for ch in 0..16 {
            if self
                .lab_receiver(id)
                .is_some_and(|s| s.has_member_key(ch, note))
            {
                self.send_lab_message(id, [0x80 | ch, note, 0]);
                released = true;
            }
        }
        released
    }
    fn send_lab_message(&mut self, id: InstrumentId, bytes: [u8; 3]) -> bool {
        // Preserve the take even if opening the audio device fails.
        self.record_lab_message(id, bytes);
        let shared = self.player.as_ref().filter(|p| p.has_instrument(id));
        let mix = if shared.is_none() {
            self.tracks
                .iter()
                .position(|t| t.instrument == Some(id))
                .map(|i| (self.track_gain(i), self.track_pan(i), self.track_fx_gain(i)))
        } else {
            None
        };
        let synth = if id == self.active_synth_id {
            &mut self.synth
        } else if let Some(s) = self.synth_instances.get_mut(&id) {
            s
        } else {
            return false;
        };
        if let Some(player) = shared {
            if !player.send_synth_midi(id, bytes) {
                self.status_message = "Lab 440 · MIDI queue is full".into();
                return false;
            }
        } else if let Some((gain, pan, fx)) = mix {
            if let Err(error) = synth.start(gain, self.utility.clone(), pan, fx) {
                synth.observe_member(bytes);
                self.report_audio_output_error(format!("Lab 440 · {error}"));
                return false;
            }
            synth.midi(bytes[0], bytes[1], bytes[2]);
        } else {
            return false;
        }
        synth.observe_member(bytes);
        if id == self.active_synth_id {
            if bytes[0] & 0xf0 == 0x90 {
                let now = std::time::Instant::now();
                self.synth_ui.note_started_at = Some(now);
                self.synth_ui.note_released_at = None;
                self.start_lfo_preview(now);
            } else if synth.active_note_count() == 0 {
                self.synth_ui.note_released_at = Some(std::time::Instant::now());
            }
        }
        true
    }
}
