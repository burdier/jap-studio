//! Choppin preserves pedal depth per channel. The other backends retain
//! their own note and pedal handling, including the MIDI channel for MPE.
use super::{InstrumentVoice, PIANO_PEDALS, SynthBackend};

impl InstrumentVoice {
    pub(super) fn live_midi(&mut self, command: u8, data1: u8, data2: u8) {
        let status = if matches!(self.synth, SynthBackend::NativeSynth(_)) {
            command
        } else {
            (command & 0xf0) | self.channel
        };
        if status & 0xf0 == 0xb0 {
            if let SynthBackend::Coopiano(piano) = &mut self.synth {
                if PIANO_PEDALS.contains(&data1) {
                    piano.live_pedal(data1, data2);
                    return;
                }
                if data1 == 121 {
                    piano.release_all_pedals();
                }
            } else if data1 == 64 {
                self.live_pedal = data2 >= 64;
                if !self.live_pedal && self.clip_pedals != 0 {
                    return;
                }
            }
        }
        self.synth.midi(status, data1, data2);
    }

    pub(super) fn release_clip_pedals(&mut self) {
        if let SynthBackend::Coopiano(piano) = &mut self.synth {
            piano.release_clip_pedals();
            return;
        }
        let mut pedals = std::mem::take(&mut self.clip_pedals);
        while pedals != 0 && !self.live_pedal {
            let channel = pedals.trailing_zeros() as u8;
            self.synth.midi(0xb0 | channel, 64, 0);
            pedals &= pedals - 1;
        }
    }
}

#[cfg(test)]
#[test]
fn first_strike_on_another_channel_uses_the_saved_or_automated_hammer_shift() {
    use crate::audio::piano::{COOPIANO, PianoSnapshot, PreparedArrangementVoice, VoiceSource};
    use elevate::musical::{
        arrangement_midi::PreparedMidiArrangement,
        clip::MidiClip,
        model::{InstrumentId, Pattern},
        time::{PPQ, Tick},
        track::DEMO_TRACKS,
    };
    let id = InstrumentId(21);
    let mut tracks = DEMO_TRACKS;
    tracks[0].instrument = Some(id);
    let mut notes = Pattern::new(Tick(PPQ)).unwrap();
    notes.add_note(id, Tick(0), Tick(PPQ), 60, 90).unwrap();
    let mut clip = MidiClip::new("Keys", 0, 0., notes);
    clip.channel = 12;
    let plan = PreparedMidiArrangement::compile(&[clip], &tracks, 48000, 120.).unwrap();
    let render = |depth, params: &[(u32, f64)]| {
        let snapshot = PianoSnapshot {
            path: COOPIANO.into(),
            midi: vec![(0xb0, 67, depth)],
            master_volume: 0.7,
            settings: Default::default(),
            filter: Default::default(),
        };
        let mut voice =
            PreparedArrangementVoice::prepare(id, VoiceSource::Piano(snapshot), 48000).unwrap();
        let mut audio = vec![[0.; 2]; 7200];
        voice.render_timed_params(&plan, 0, &mut audio, None, params);
        audio
    };
    let shifted = render(127, &[]);
    assert!(shifted != render(0, &[]));
    assert!(shifted == render(0, &[(19, 1.)]));
}
