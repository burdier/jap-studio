//! Serialize Hay Chop mode edits with preview MIDI. Reopening the device at
//! the next key press could collapse a complete Gate gesture into one callback.
use super::{COMMAND_QUEUE_CAP, NoteCommand, PianoPlayer, voice::PreparedVoices};
use crate::audio::sampler::SfizzEngine;
use elevate::musical::model::InstrumentId;
use rtrb::{Consumer, Producer, RingBuffer};

enum Message {
    Play(NoteCommand),
    Replace(Box<SfizzEngine>),
}

pub(super) struct Sender {
    events: Producer<Message>,
    retired: Consumer<Box<SfizzEngine>>,
    in_flight: bool,
}

pub(super) struct Receiver {
    events: Consumer<Message>,
    retire: Producer<Box<SfizzEngine>>,
}

pub(super) fn queue() -> (Sender, Receiver) {
    let (tx, rx) = RingBuffer::new(COMMAND_QUEUE_CAP);
    let (retire, retired) = RingBuffer::new(1);
    (
        Sender {
            events: tx,
            retired,
            in_flight: false,
        },
        Receiver { events: rx, retire },
    )
}

impl Sender {
    fn collect(&mut self) {
        if self.in_flight && self.retired.pop().is_ok() {
            self.in_flight = false;
        }
    }

    pub(super) fn send(&mut self, cmd: NoteCommand) {
        self.collect();
        let _ = self.events.push(Message::Play(cmd));
    }

    fn replace(&mut self, engine: SfizzEngine) -> Result<(), SfizzEngine> {
        self.collect();
        if self.in_flight || self.events.slots() == 0 {
            return Err(engine);
        }
        // This is the only producer. A new swap cannot be posted until
        // the previous return slot was collected on this thread.
        self.in_flight = true;
        let sent = self.events.push(Message::Replace(Box::new(engine)));
        debug_assert!(sent.is_ok());
        Ok(())
    }
}

impl Receiver {
    pub(super) fn next(
        &mut self,
        voices: &mut PreparedVoices,
        id: InstrumentId,
    ) -> Option<NoteCommand> {
        match self.events.pop().ok()? {
            Message::Play(cmd) => Some(cmd),
            Message::Replace(mut new) => {
                voices.swap_sampler(id, &mut new);
                let returned = self.retire.push(new);
                debug_assert!(returned.is_ok());
                // Reset instance key ownership before processing later MIDI.
                Some(NoteCommand::AllOff)
            }
        }
    }
}

impl PianoPlayer {
    pub(crate) fn replace_sampler(&mut self, mut engine: SfizzEngine) -> Result<(), SfizzEngine> {
        if self.failed() {
            return Err(engine);
        }
        let Ok(sender) = self.commands.get_mut() else {
            return Err(engine);
        };
        engine.set_sample_rate(self.sample_rate);
        sender.replace(engine)
    }
}

#[cfg(test)]
#[test]
fn changing_mode_keeps_midi_order_and_returns_the_old_engine_off_audio_thread() {
    use super::{InstrumentState, SynthBackend};
    use crate::audio::sampler::{SamplerSnapshot, sine_asset};
    use elevate::devices::sampler::{SamplerParams, chop::Page};
    use std::sync::Arc;
    let make = |page| {
        let asset = sine_asset(400., 1.);
        let weak = Arc::downgrade(&asset);
        let mut params = SamplerParams::chop_instrument();
        params.chop.as_mut().unwrap().select_page(page);
        params.sync_chop();
        let s = SfizzEngine::prepare(
            SamplerSnapshot {
                asset,
                params,
                live_hits: None,
            },
            48000,
        )
        .unwrap();
        (s, weak)
    };
    let (classic, old_asset) = make(Page::Classic);
    let (shot, _) = make(Page::Shot);
    let (slice, _) = make(Page::Slice);
    let (mut tx, mut rx) = queue();
    let id = InstrumentId(0);
    let mut voices = PreparedVoices::new();
    let state = Arc::new(InstrumentState::new(1., Default::default(), 0., 1.));
    assert!(
        voices
            .insert(id, SynthBackend::Sampler(classic), state)
            .is_ok()
    );
    tx.send(NoteCommand::On {
        note: 60,
        velocity: 85,
    });
    assert!(tx.replace(shot).is_ok());
    let slice = tx
        .replace(slice)
        .err()
        .expect("busy, retain the replacement");
    tx.send(NoteCommand::On {
        note: 60,
        velocity: 105,
    });
    tx.send(NoteCommand::Off { note: 60 });
    while let Some(cmd) = rx.next(&mut voices, id) {
        voices.command(id, cmd);
    }
    let mut output = [[0.; 2]; 512];
    for _ in 0..8 {
        voices.render(&mut output);
    }
    assert!(
        output.iter().any(|frame| frame[0].abs() > 0.03),
        "new Trigger must survive key up"
    );
    assert!(
        old_asset.upgrade().is_some(),
        "retired engine left the callback alive"
    );
    assert!(tx.replace(slice).is_ok());
    assert!(
        old_asset.upgrade().is_none(),
        "control thread reclaimed the engine"
    );
}
