//! Isolated hardware MIDI input adapter (ALSA/PipeWire via `midir`) + `rtrb` queue.
//! Does not import GPUI. Converts incoming MIDI bytes to `MidiMessage` without blocking the MIDI thread.
use elevate::musical::midi::{MidiInputEvent, MidiMessage, PIANO_PEDALS};
use midir::{Ignore, MidiInput, MidiInputConnection};
use rtrb::{Consumer, RingBuffer};
use std::collections::HashSet;
use std::time::{Duration, Instant};

const QUEUE_CAPACITY: usize = 512;
const HOTPLUG_SCAN_INTERVAL: Duration = Duration::from_millis(1200);

#[derive(Debug, Clone, Copy)]
pub(crate) struct TimestampedMidiInput {
    pub event: HardwareMessage,
    pub at: Instant,
    port_index: usize,
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum HardwareMessage {
    Routed(MidiInputEvent),
    AllSoundOff(MidiInputEvent),
    Pressure([u8; 3]),
}
impl HardwareMessage {
    fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
            // The generic parser collapses CC120 and CC123 to AllNotesOff.
            // Preserve the hard cut even when a Trigger key was already released.
            &[0xb0..=0xbf, 120, value] if value <= 127 => {
                MidiMessage::input_from_bytes(bytes).map(Self::AllSoundOff)
            }
            &[status @ 0xd0..=0xdf, value] if value <= 127 => {
                Some(Self::Pressure([status, value, 0]))
            }
            &[status @ 0xa0..=0xaf, note, value] if note <= 127 && value <= 127 => {
                Some(Self::Pressure([status, note, value]))
            }
            _ => MidiMessage::input_from_bytes(bytes).map(Self::Routed),
        }
    }
}

struct PortStream {
    name: String,
    _connection: MidiInputConnection<()>,
    consumer: Consumer<TimestampedMidiInput>,
    held: HardwareHeld,
}

/// Only remember messages drained by the UI. A lost port can no longer
/// deliver key-up or pedal-up. Other input sources share the MIDI server,
/// so a global panic would also release the computer keyboard.
#[derive(Default)]
struct HardwareHeld {
    notes: Vec<(u8, u8)>,
    pedals: [[bool; 3]; 16],
    bend: [i16; 16],
}
impl HardwareHeld {
    fn observe(&mut self, event: MidiInputEvent) {
        let ch = event.channel & 15;
        let i = usize::from(ch);
        match event.message {
            MidiMessage::NoteOff { note } | MidiMessage::NoteOn { note, velocity: 0 } => {
                if let Some(index) = self.notes.iter().rposition(|key| *key == (ch, note)) {
                    self.notes.swap_remove(index);
                }
            }
            // Bound malformed streams of missing releases like the MIDI server.
            MidiMessage::NoteOn { note, .. } if self.notes.len() < 4096 => {
                self.notes.push((ch, note))
            }
            MidiMessage::PitchBend { bend } => self.bend[i] = bend,
            MidiMessage::ControlChange { cc: 121, .. } => {
                self.pedals[i].fill(false);
                self.bend[i] = 0;
            }
            MidiMessage::ControlChange { cc, value } => {
                if let Some(index) = PIANO_PEDALS.iter().position(|&p| p == cc) {
                    self.pedals[i][index] = value != 0;
                }
            }
            MidiMessage::AllNotesOff => *self = Self::default(),
            _ => {}
        }
    }
    fn release(self, keyboard_pedal: bool) -> Vec<MidiInputEvent> {
        let mut out: Vec<_> = self
            .notes
            .into_iter()
            .map(|(channel, note)| MidiInputEvent {
                channel,
                message: MidiMessage::NoteOff { note },
            })
            .collect();
        for channel in 0..16u8 {
            let i = usize::from(channel);
            for (cc, active) in PIANO_PEDALS.into_iter().zip(self.pedals[i]) {
                if active && !(cc == 64 && channel == 0 && keyboard_pedal) {
                    out.push(MidiInputEvent {
                        channel,
                        message: MidiMessage::ControlChange { cc, value: 0 },
                    });
                }
            }
            if self.bend[i] != 0 {
                out.push(MidiInputEvent {
                    channel,
                    message: MidiMessage::PitchBend { bend: 0 },
                });
            }
        }
        out
    }
}

pub(crate) struct MidiHardwareIn {
    streams: Vec<PortStream>,
    last_scan: Instant,
    disconnected: Vec<HardwareHeld>,
}

impl Default for MidiHardwareIn {
    fn default() -> Self {
        Self::connect_all()
    }
}

impl MidiHardwareIn {
    pub fn connect_all() -> Self {
        let mut this = Self {
            streams: Vec::new(),
            disconnected: Vec::new(),
            last_scan: Instant::now() - HOTPLUG_SCAN_INTERVAL,
        };
        this.reconnect();
        this
    }

    fn connect_port(
        _scanner: &MidiInput,
        port: &midir::MidiInputPort,
        name: String,
    ) -> Option<PortStream> {
        let mut input = MidiInput::new("hay-daw-in").ok()?;
        input.ignore(Ignore::ActiveSense);
        let (mut producer, consumer) = RingBuffer::new(QUEUE_CAPACITY);
        let connection = input
            .connect(
                port,
                "hay-midi-port",
                move |_timestamp, bytes, ()| {
                    let at = Instant::now();
                    if let Some(event) = HardwareMessage::parse(bytes) {
                        let _ = producer.push(TimestampedMidiInput {
                            event,
                            at,
                            port_index: 0,
                        });
                    }
                },
                (),
            )
            .ok()?;
        Some(PortStream {
            name,
            _connection: connection,
            consumer,
            held: HardwareHeld::default(),
        })
    }

    pub fn reconnect(&mut self) {
        // A manual rescan replaces even same-name ports. Flush their old
        // ownership before the first attack from a replacement connection.
        self.disconnected
            .extend(self.streams.drain(..).map(|s| s.held));
        self.last_scan = Instant::now();
        let Ok(scanner) = MidiInput::new("hay-daw-scan") else {
            return;
        };
        for port in scanner.ports() {
            let Ok(name) = scanner.port_name(&port) else {
                continue;
            };
            if name.to_lowercase().contains("midi through") {
                continue;
            }
            if let Some(stream) = Self::connect_port(&scanner, &port, name) {
                self.streams.push(stream);
            }
        }
    }

    /// Differential hot-plug: connects new ports and removes disconnected ones without cutting active notes.
    pub fn poll_hotplug(&mut self) -> Option<(Vec<String>, Vec<String>)> {
        if self.last_scan.elapsed() < HOTPLUG_SCAN_INTERVAL {
            return None;
        }
        self.last_scan = Instant::now();
        let Ok(scanner) = MidiInput::new("hay-daw-scan") else {
            return None;
        };
        let mut available: Vec<(String, midir::MidiInputPort)> = Vec::new();
        let mut available_names: HashSet<String> = HashSet::new();
        for port in scanner.ports() {
            let Ok(name) = scanner.port_name(&port) else {
                continue;
            };
            if name.to_lowercase().contains("midi through") {
                continue;
            }
            if available_names.insert(name.clone()) {
                available.push((name, port));
            }
        }

        // 1. Remove only ports that disappeared from the system.
        let mut removed = Vec::new();
        self.streams.retain_mut(|s| {
            if available_names.contains(&s.name) {
                true
            } else {
                self.disconnected.push(std::mem::take(&mut s.held));
                removed.push(s.name.clone());
                false
            }
        });

        // 2. Connect only new ports without touching existing connections.
        let existing: HashSet<String> = self.streams.iter().map(|s| s.name.clone()).collect();
        let mut added = Vec::new();
        for (name, port) in available {
            if existing.contains(&name) {
                continue;
            }
            if let Some(stream) = Self::connect_port(&scanner, &port, name.clone()) {
                self.streams.push(stream);
                added.push(name);
            }
        }

        if added.is_empty() && removed.is_empty() {
            None
        } else {
            Some((added, removed))
        }
    }

    pub fn port_names(&self) -> Vec<&str> {
        self.streams.iter().map(|s| s.name.as_str()).collect()
    }

    pub fn has_ports(&self) -> bool {
        !self.streams.is_empty()
    }

    pub fn forget_held(&mut self) {
        self.disconnected.clear();
        for stream in &mut self.streams {
            stream.held = HardwareHeld::default();
        }
    }

    pub fn disconnected_releases(&mut self, keyboard_pedal: bool) -> Vec<MidiInputEvent> {
        let mut releases = Vec::new();
        for mut held in self.disconnected.drain(..) {
            // A surviving port may still own the same channel's controllers.
            for stream in &self.streams {
                for i in 0..16 {
                    for (active, other) in held.pedals[i].iter_mut().zip(stream.held.pedals[i]) {
                        *active &= !other;
                    }
                    if stream.held.bend[i] != 0 {
                        held.bend[i] = 0;
                    }
                }
            }
            releases.extend(held.release(keyboard_pedal));
        }
        releases
    }

    pub fn drain(&mut self) -> Vec<TimestampedMidiInput> {
        let mut out = Vec::new();
        for (port_index, stream) in self.streams.iter_mut().enumerate() {
            while let Ok(mut msg) = stream.consumer.pop() {
                msg.port_index = port_index;
                out.push(msg);
            }
        }
        if out.len() > 1 {
            out.sort_by_key(|item| item.at);
        }
        for item in &out {
            match item.event {
                HardwareMessage::AllSoundOff(_)
                | HardwareMessage::Routed(MidiInputEvent {
                    message: MidiMessage::AllNotesOff,
                    ..
                }) => self.forget_held(),
                HardwareMessage::Routed(event) => self.streams[item.port_index].held.observe(event),
                HardwareMessage::Pressure(_) => {}
            }
        }
        out
    }
}

#[test]
fn pressure_keeps_channel_and_polyphonic_key() {
    assert!(matches!(
        HardwareMessage::parse(&[0xd3, 98]),
        Some(HardwareMessage::Pressure([0xd3, 98, 0]))
    ));
    assert!(matches!(
        HardwareMessage::parse(&[0xa5, 67, 124]),
        Some(HardwareMessage::Pressure([0xa5, 67, 124]))
    ));
    assert!(HardwareMessage::parse(&[0xd3]).is_none());
}

#[cfg(test)]
mod unplug_tests {
    use super::*;
    use elevate::musical::{
        midi::{MidiServer, MidiTarget},
        model::InstrumentId,
    };

    #[test]
    fn all_sound_off_survives_without_held_keys_but_cc123_stays_a_release() {
        let target = MidiTarget::Instrument(InstrumentId(42));
        let mut server = MidiServer::default();
        server.focus(Some(target));
        for bytes in [[0x9b, 60, 99], [0x8b, 60, 0]] {
            server.publish_inputs([MidiMessage::input_from_bytes(&bytes).unwrap()]);
        }
        let Some(HardwareMessage::AllSoundOff(cut)) = HardwareMessage::parse(&[0xbb, 120, 0])
        else {
            panic!("lost hard cut");
        };
        assert_eq!(cut.channel, 11);
        assert_eq!(cut.message, MidiMessage::AllNotesOff);
        assert!(server.publish_inputs([cut]).is_empty());
        assert_eq!(server.active_targets(), &[target]);
        assert!(
            matches!(HardwareMessage::parse(&[0xbb, 123, 0]), Some(HardwareMessage::Routed(event)) if event == cut)
        );
        assert!(HardwareMessage::parse(&[0xbb, 120]).is_none());
    }

    #[test]
    fn controller_reset_keeps_keys_and_other_channels_on_reconnect() {
        let mut held = HardwareHeld::default();
        for bytes in [
            [0x92, 66, 102],
            [0xb2, 64, 127],
            [0xb3, 64, 127],
            [0xe2, 0, 96],
            [0xb2, 121, 0],
        ] {
            held.observe(MidiMessage::input_from_bytes(&bytes).unwrap());
        }
        let mut hardware = MidiHardwareIn {
            streams: Vec::new(),
            disconnected: vec![held],
            last_scan: Instant::now(),
        };
        assert_eq!(
            hardware.disconnected_releases(false),
            [
                MidiMessage::input_from_bytes(&[0x82, 66, 0]).unwrap(),
                MidiMessage::input_from_bytes(&[0xb3, 64, 0]).unwrap(),
            ]
        );
        assert!(hardware.disconnected_releases(false).is_empty());
    }

    #[test]
    fn unplug_releases_only_pending_hardware_ownership_and_centers_bend() {
        let target = MidiTarget::Instrument(InstrumentId(2));
        let mut server = MidiServer::new(Some(target));
        let mut held = HardwareHeld::default();
        server.publish([MidiMessage::NoteOn {
            note: 60,
            velocity: 77,
        }]);
        for bytes in [
            [0x90, 60, 127],
            [0x92, 65, 95],
            [0x92, 65, 44],
            [0x92, 65, 0],
            [0x92, 67, 78],
            [0x82, 67, 12],
            [0xb2, 64, 127],
            [0xe2, 0, 96],
        ] {
            let input = MidiMessage::input_from_bytes(&bytes).unwrap();
            held.observe(input);
            server.publish_inputs([input]);
        }
        let released = server.publish_inputs(held.release(false));
        assert_eq!(server.held_keys().collect::<Vec<_>>(), [(target, 60)]);
        assert_eq!(
            released.into_iter().map(|r| r.message).collect::<Vec<_>>(),
            [
                MidiMessage::NoteOff { note: 65 },
                MidiMessage::ControlChange { cc: 64, value: 0 },
                MidiMessage::PitchBend { bend: 0 },
            ]
        );
    }

    #[test]
    fn unplug_clears_partial_damper_sostenuto_and_soft_pedal() {
        let mut held = HardwareHeld::default();
        for bytes in [[0xb0, 64, 52], [0xb0, 66, 127], [0xb0, 67, 36]] {
            held.observe(MidiMessage::input_from_bytes(&bytes).unwrap());
        }
        assert_eq!(
            held.release(false),
            PIANO_PEDALS.map(|cc| MidiInputEvent {
                channel: 0,
                message: MidiMessage::ControlChange { cc, value: 0 },
            })
        );
    }

    #[test]
    fn unplug_leaves_computer_sustain_alone_and_panic_clears_pending_releases() {
        let mut held = HardwareHeld::default();
        held.observe(MidiMessage::input_from_bytes(&[0xb0, 64, 127]).unwrap());
        assert!(std::mem::take(&mut held).release(true).is_empty());
        for bytes in [[0x90, 60, 127], [0xb0, 64, 127], [0xb0, 123, 0]] {
            held.observe(MidiMessage::input_from_bytes(&bytes).unwrap());
        }
        assert!(held.release(false).is_empty());
    }
}
