//! A live gesture controls the whole keyboard. Remember each channel's
//! sequenced position underneath it so lifting a foot resumes the clip.
use super::Coopiano;
use elevate::musical::midi::PIANO_PEDALS;

#[derive(Clone, Copy, Default)]
pub(super) struct Pedal {
    initial: u8,
    live: u8,
    sequenced: [Option<u8>; 16],
}

impl Pedal {
    fn depth(&self, channel: usize) -> u8 {
        if self.live != 0 {
            self.live
        } else {
            self.sequenced[channel].unwrap_or(self.initial)
        }
    }
}

impl Coopiano {
    fn change_pedal(&mut self, cc: u8, edit: impl FnOnce(&mut Pedal)) {
        let Some(index) = PIANO_PEDALS.iter().position(|&p| p == cc) else {
            return;
        };
        let before = self.pedals[index];
        edit(&mut self.pedals[index]);
        for channel in 0..16 {
            let depth = self.pedals[index].depth(channel);
            if depth != before.depth(channel) {
                self.midi(0xb0 | channel as u8, cc, depth);
            }
        }
    }

    pub fn initial_pedal(&mut self, cc: u8, value: u8) {
        self.change_pedal(cc, |pedal| pedal.initial = value.min(127));
    }

    pub fn reset_for_plan(&mut self) {
        // Audition sends the keyboard settings before starting the pattern.
        // Carry them over as defaults that recorded gestures can override.
        let previous = self.pedals;
        self.reset();
        for (cc, pedal) in PIANO_PEDALS.into_iter().zip(previous) {
            self.initial_pedal(cc, pedal.live.max(pedal.initial));
        }
    }

    pub fn live_pedal(&mut self, cc: u8, value: u8) {
        self.change_pedal(cc, |pedal| {
            pedal.initial = 0;
            pedal.live = if cc == 66 && value < 64 {
                0
            } else {
                value.min(127)
            };
        });
    }

    pub fn automated_pedal(&mut self, channel: u8, cc: u8, value: u8) {
        let Some(index) = PIANO_PEDALS.iter().position(|&p| p == cc) else {
            return;
        };
        let channel = usize::from(channel & 15);
        let pedal = &mut self.pedals[index];
        let before = pedal.depth(channel);
        pedal.sequenced[channel] = Some(value.min(127));
        let depth = pedal.depth(channel);
        if depth != before {
            self.midi(0xb0 | channel as u8, cc, depth);
        }
    }

    pub fn release_clip_pedals(&mut self) {
        for cc in PIANO_PEDALS {
            self.change_pedal(cc, |pedal| pedal.sequenced.fill(None));
        }
    }

    pub(super) fn reset_pedal_channel(&mut self, channel: u8) {
        // A recorded CC121 resets this channel even when the next control
        // point repeats the previous depth. A live reset already lifted all feet.
        for (index, cc) in PIANO_PEDALS.into_iter().enumerate() {
            self.pedals[index].sequenced[usize::from(channel)] = Some(0);
            let live = self.pedals[index].live;
            if live != 0 {
                self.midi(0xb0 | channel, cc, live);
            }
        }
    }

    pub fn release_all_pedals(&mut self) {
        self.pedals = Default::default();
        for channel in 0..16 {
            for cc in PIANO_PEDALS {
                self.midi(0xb0 | channel, cc, 0);
            }
        }
    }
}
