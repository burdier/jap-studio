//! Live input is independent of the transport, the selected notes and the MIDI clip.
use super::navigation::RollViewport;
use crate::ui::DawApp;
use elevate::musical::midi::{MidiInputEvent, MidiMessage, MidiTarget};

impl RollViewport {
    /// Keep a visible chord steady. If a leap leaves the grid, include the held
    /// notes where possible and give priority to the most recent attack.
    pub(in crate::ui) fn reveal_pitch(&mut self, pitch: u8, held: &[bool; 128]) {
        let rows = self.visible_rows();
        let top = self.bounded_top_pitch();
        let key = f32::from(pitch);
        if key <= top && key >= top + 1.0 - rows {
            return;
        }
        let mut low = key;
        let mut high = key;
        for (p, down) in held.iter().enumerate() {
            if *down {
                low = low.min(p as f32);
                high = high.max(p as f32);
            }
        }
        let center = if high - low + 1.0 <= rows {
            (high + low) * 0.5
        } else {
            key
        };
        self.top_pitch = center + (rows - 1.0) * 0.5;
        self.top_pitch = self.bounded_top_pitch();
    }
}

impl DawApp {
    pub(in crate::ui) fn roll_input_batch(
        &mut self,
        inputs: &[MidiInputEvent],
        unrouted: bool,
    ) -> Option<u8> {
        let mut newest = None;
        let counts = &mut self.piano_roll.unrouted_keys;
        for input in inputs {
            match input.message {
                MidiMessage::NoteOn { note, velocity } if velocity > 0 && note < 128 => {
                    newest = Some(note);
                    if unrouted {
                        let count = &mut counts[note as usize];
                        *count = count.saturating_add(1);
                    }
                }
                MidiMessage::NoteOff { note } | MidiMessage::NoteOn { note, velocity: 0 }
                    if unrouted && note < 128 =>
                {
                    let count = &mut counts[note as usize];
                    *count = count.saturating_sub(1);
                }
                MidiMessage::AllNotesOff => {
                    counts.fill(0);
                    newest = None;
                }
                _ => {}
            }
        }
        newest
    }

    pub(in crate::ui) fn roll_live_keys(&self, drums: bool) -> [bool; 128] {
        let mut keys = [false; 128];
        if drums {
            if let Some(key) = self.pattern_editor.roll.keyboard_key {
                keys[key as usize] = true;
            }
        } else {
            if self.midi_server.active_target().is_none() {
                keys = self.piano_roll.unrouted_keys.map(|count| count != 0);
            }
            for pitch in [
                self.piano_roll.audition_pitch(),
                self.instrument.mouse_note(),
                self.sampler.mouse,
                self.synth.mouse,
                self.vst.mouse,
            ]
            .into_iter()
            .flatten()
            {
                if let Some(down) = keys.get_mut(pitch as usize) {
                    *down = true;
                }
            }
        }
        for (target, pitch) in self.midi_server.held_keys() {
            if (target == MidiTarget::Sequencer) == drums
                && let Some(down) = keys.get_mut(pitch as usize)
            {
                *down = true;
            }
        }
        keys
    }

    pub(in crate::ui) fn follow_played_key(&mut self, drums: bool, pitch: u8) {
        if !self.piano_roll.follow_keys || pitch > 127 {
            return;
        }
        if drums {
            let roll = &self.pattern_editor.roll;
            if roll.piece.is_none() || roll.dragging() {
                return;
            }
        } else {
            let roll = &self.piano_roll;
            if !roll.open
                || roll.drag.is_some()
                || roll.pitch_drag.is_some()
                || roll.keyboard_dragging
                || roll.paint_stroke.is_some()
                || roll.control_drag
                || roll.lane_span.is_some()
                || roll.ruler_drag
            {
                return;
            }
        }
        let keys = self.roll_live_keys(drums);
        if drums {
            self.pattern_editor.roll.viewport.reveal_pitch(pitch, &keys);
        } else {
            self.piano_roll.viewport.reveal_pitch(pitch, &keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::midi::MidiServer;

    #[test]
    fn key_stays_lit_until_last_channel_releases_and_clears_on_panic() {
        let target = MidiTarget::Sequencer;
        let mut server = MidiServer::new(Some(target));
        let on = |channel| MidiInputEvent {
            channel,
            message: MidiMessage::NoteOn {
                note: 60,
                velocity: 80,
            },
        };
        let off = |channel| MidiInputEvent {
            channel,
            message: MidiMessage::NoteOff { note: 60 },
        };
        server.publish_inputs([on(0), on(1), off(0)]);
        assert_eq!(server.held_keys().collect::<Vec<_>>(), vec![(target, 60)]);
        server.publish_inputs([off(1)]);
        assert!(server.held_keys().next().is_none());
        server.publish_inputs([on(0)]);
        server.release_all();
        assert!(server.held_keys().next().is_none());
    }
}
