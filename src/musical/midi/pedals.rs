//! Pedals from several input channels share one keyboard at each live target.
use super::{MidiMessage, MidiTarget, RoutedMidi};
use std::collections::HashMap;

/// Damper, sostenuto and una corda.
pub const PIANO_PEDALS: [u8; 3] = [64, 66, 67];

#[derive(Debug, Default)]
pub(super) struct Pedals {
    inputs: [[u8; 16]; 3],
    sent: HashMap<MidiTarget, [u8; 3]>,
}

impl Pedals {
    pub fn set(&mut self, channel: u8, cc: u8, value: u8) -> bool {
        let Some(index) = PIANO_PEDALS.iter().position(|&p| p == cc) else {
            return false;
        };
        self.inputs[index][usize::from(channel.min(15))] = value.min(127);
        true
    }

    pub fn sync(&mut self, targets: &[MidiTarget], out: &mut Vec<RoutedMidi>) {
        // A second controller can lift the dampers further. Releasing it
        // restores the depth still held by the first controller.
        let depths = self
            .inputs
            .map(|channels| channels.into_iter().max().unwrap_or(0));
        for &target in targets {
            let sent = self.sent.entry(target).or_default();
            for (i, cc) in PIANO_PEDALS.into_iter().enumerate() {
                let value = depths[i];
                if sent[i] != value {
                    sent[i] = value;
                    out.push(RoutedMidi {
                        target,
                        message: MidiMessage::ControlChange { cc, value },
                    });
                }
            }
        }
    }

    pub fn reset_channel(&mut self, channel: u8) {
        for channels in &mut self.inputs {
            channels[usize::from(channel.min(15))] = 0;
        }
        // CC121 also reset each merged receiver. Resend any other owners.
        self.sent.clear();
    }

    pub fn release(&mut self, target: MidiTarget, out: &mut Vec<RoutedMidi>) {
        if let Some(depths) = self.sent.remove(&target) {
            for (cc, depth) in PIANO_PEDALS.into_iter().zip(depths) {
                if depth != 0 {
                    out.push(RoutedMidi {
                        target,
                        message: MidiMessage::ControlChange { cc, value: 0 },
                    });
                }
            }
        }
    }

    pub fn release_all(&mut self, targets: &[MidiTarget], out: &mut Vec<RoutedMidi>) {
        self.inputs.fill([0; 16]);
        for &target in targets {
            self.release(target, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        midi::{MidiInputEvent, MidiServer},
        model::InstrumentId,
    };

    fn control(cc: u8, value: u8) -> MidiMessage {
        MidiMessage::ControlChange { cc, value }
    }

    #[test]
    fn partial_pedals_follow_focus_and_stop_releases_before_note_off() {
        let [first, next] = [7, 8].map(|id| MidiTarget::Instrument(InstrumentId(id)));
        let mut server = MidiServer::new(Some(first));
        let down = [control(64, 53), control(66, 127), control(67, 39)];
        let up = PIANO_PEDALS.map(|cc| control(cc, 0));
        let send = |target, message| RoutedMidi { target, message };
        assert_eq!(server.publish(down), down.map(|msg| send(first, msg)));
        let handoff = server.focus(Some(next));
        assert_eq!(handoff[..3], up.map(|msg| send(first, msg)));
        assert_eq!(handoff[3..], down.map(|msg| send(next, msg)));
        server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 80,
        }]);
        let stop = server.release_all();
        assert_eq!(stop[..3], up.map(|msg| send(next, msg)));
        assert_eq!(stop[3..], [send(next, MidiMessage::NoteOff { note: 60 })]);
        assert!(server.focus(Some(first)).is_empty());
    }

    #[test]
    fn lifting_or_resetting_one_controller_restores_the_other_channels_depth() {
        let target = MidiTarget::Instrument(InstrumentId(5));
        let mut server = MidiServer::new(Some(target));
        let input = |channel, cc, value| MidiInputEvent {
            channel,
            message: control(cc, value),
        };
        let output = server.publish_inputs([
            input(1, 64, 52),
            input(1, 64, 59),
            input(2, 64, 113),
            input(1, 64, 60),
            input(2, 64, 0),
            input(2, 67, 48),
            input(2, 121, 0),
        ]);
        assert_eq!(
            output
                .into_iter()
                .map(|event| event.message)
                .collect::<Vec<_>>(),
            [
                control(64, 52),
                control(64, 59),
                control(64, 113),
                control(64, 60),
                control(67, 48),
                control(121, 0),
                control(64, 60),
            ]
        );
        assert_eq!(
            server.release_all(),
            [RoutedMidi {
                target,
                message: control(64, 0)
            }]
        );
    }
}
