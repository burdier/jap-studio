//! Preview the active clip's instrument or drum piece without changing MIDI focus.
use crate::ui::DawApp;
use elevate::musical::{
    clip::MidiClip,
    controller::DEFAULT_VELOCITY,
    drums::DrumKitId,
    midi::{MidiMessage, MidiTarget, RoutedMidi},
    model::InstrumentId,
    track::Track,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum RollAuditionTarget {
    Instrument(InstrumentId),
    DrumPiece(InstrumentId),
}

impl RollAuditionTarget {
    fn for_clip(clip: &MidiClip, tracks: &[Track], kit: DrumKitId) -> Option<Self> {
        if let Some(target) = clip.drum_target.filter(|_| clip.routes_to_drums(tracks)) {
            return (target.kit == kit).then_some(Self::DrumPiece(target.piece));
        }
        tracks.get(clip.track)?.instrument.map(Self::Instrument)
    }
}

impl DawApp {
    pub(in crate::ui) fn audition_roll_pitch(&mut self, pitch: u8) {
        self.audition_roll_note(pitch, DEFAULT_VELOCITY);
    }

    pub(in crate::ui) fn audition_roll_note(&mut self, pitch: u8, velocity: u8) {
        let target = self.timeline.midi_clip.as_ref().and_then(|clip| {
            RollAuditionTarget::for_clip(clip, &self.tracks, self.pattern_editor.session.kit.id)
        });
        if self.piano_roll.audition_note == target.map(|target| (target, pitch)) {
            return;
        }
        self.release_roll_audition();
        let Some(target) = target else {
            return;
        };
        match target {
            RollAuditionTarget::Instrument(id) => {
                if !self.can_audition_instrument_note(id, pitch) {
                    return;
                }
                self.send_roll_instrument_midi(
                    id,
                    MidiMessage::NoteOn {
                        note: pitch,
                        velocity,
                    },
                );
            }
            RollAuditionTarget::DrumPiece(piece) => {
                if !self.trigger_drum_audition(piece, pitch, velocity) {
                    return;
                }
            }
        }
        self.piano_roll.audition_note = Some((target, pitch));
    }

    pub(in crate::ui) fn stop_roll_audition(&mut self) {
        self.release_roll_audition();
        self.piano_roll.keyboard_dragging = false;
    }

    fn release_roll_audition(&mut self) {
        match self.piano_roll.audition_note.take() {
            Some((RollAuditionTarget::Instrument(id), note)) => {
                self.send_roll_instrument_midi(id, MidiMessage::NoteOff { note });
            }
            Some((RollAuditionTarget::DrumPiece(piece), note)) => {
                self.release_drum_audition(piece, note);
            }
            None => {}
        }
    }

    fn send_roll_instrument_midi(&mut self, id: InstrumentId, message: MidiMessage) {
        // The selected sampler path starts its audition stream if necessary.
        let selected_sampler = self.active_sampler_id;
        if self.is_sampler_id(id) {
            self.activate_sampler(id);
        }
        self.dispatch_routed_midi([RoutedMidi {
            target: MidiTarget::Instrument(id),
            message,
        }]);
        self.activate_sampler(selected_sampler);
    }

    pub(super) fn can_audition_instrument_note(&self, id: InstrumentId, note: u8) -> bool {
        if id == self.instrument.id() {
            !self.instrument.held(note)
        } else if let Some(piano) = self.piano_instances.get(&id) {
            !piano.held(note)
        } else if id == self.active_sampler_id {
            !self.sampler.held(note)
        } else if let Some(sampler) = self.sampler_instances.get(&id) {
            !sampler.held(note)
        } else if id == self.active_synth_id {
            !self.synth.held(note)
        } else if let Some(synth) = self.synth_instances.get(&id) {
            !synth.held(note)
        } else if id == self.vst.id {
            !self.vst.held.contains(&note)
        } else {
            self.vst_instances
                .get(&id)
                .is_some_and(|vst| !vst.held.contains(&note))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        drums::{DrumClipTarget, DrumPatternId},
        model::Pattern,
        time::{PPQ, Tick},
        track::TrackKind,
    };

    #[test]
    fn audition_uses_the_clip_track_or_its_drum_piece() {
        let mut sampler = Track::new("Sampler", TrackKind::Synth);
        sampler.instrument = Some(InstrumentId(2));
        let mut piano = Track::new("Piano", TrackKind::Synth);
        piano.instrument = Some(InstrumentId(1));
        let drum_track = Track::new("808", TrackKind::Drum);
        let tracks = [piano, sampler, drum_track];
        let mut clip = MidiClip::new("Clip", 1, 0., Pattern::new(Tick(PPQ)).unwrap());
        let kit = DrumKitId(4);
        assert_eq!(
            RollAuditionTarget::for_clip(&clip, &tracks, kit),
            Some(RollAuditionTarget::Instrument(InstrumentId(2)))
        );

        clip.track = 2;
        assert_eq!(RollAuditionTarget::for_clip(&clip, &tracks, kit), None);
        clip.drum_target = Some(DrumClipTarget {
            kit,
            piece: InstrumentId(1),
            pattern: DrumPatternId(1),
            linked: false,
        });
        assert_eq!(
            RollAuditionTarget::for_clip(&clip, &tracks, kit),
            Some(RollAuditionTarget::DrumPiece(InstrumentId(1)))
        );
        assert_eq!(
            RollAuditionTarget::for_clip(&clip, &tracks, DrumKitId(5)),
            None
        );

        // A clip moved onto a sampler can still carry its previous drum target until publication.
        clip.track = 1;
        assert_eq!(
            RollAuditionTarget::for_clip(&clip, &tracks, kit),
            Some(RollAuditionTarget::Instrument(InstrumentId(2)))
        );
    }
}
