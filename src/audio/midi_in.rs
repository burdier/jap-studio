//! Isolated hardware MIDI input adapter (ALSA/PipeWire via `midir`) + `rtrb` queue.
//! Does not import GPUI. Converts incoming MIDI bytes to `MidiMessage` without blocking the MIDI thread.
use elevate::musical::midi::{MidiInputEvent, MidiMessage};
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
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum HardwareMessage {
    Routed(MidiInputEvent),
    Pressure([u8; 3]),
}
impl HardwareMessage {
    fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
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
}

pub(crate) struct MidiHardwareIn {
    streams: Vec<PortStream>,
    last_scan: Instant,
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
                        let _ = producer.push(TimestampedMidiInput { event, at });
                    }
                },
                (),
            )
            .ok()?;
        Some(PortStream {
            name,
            _connection: connection,
            consumer,
        })
    }

    pub fn reconnect(&mut self) {
        self.streams.clear();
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
        self.streams.retain(|s| {
            if available_names.contains(&s.name) {
                true
            } else {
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

    pub fn drain(&mut self) -> Vec<TimestampedMidiInput> {
        let mut out = Vec::new();
        for stream in &mut self.streams {
            while let Ok(msg) = stream.consumer.pop() {
                out.push(msg);
            }
        }
        if out.len() > 1 {
            out.sort_by_key(|item| item.at);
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
