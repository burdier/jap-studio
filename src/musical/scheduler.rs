//! Immutable plan prepared outside the callback; allocation-free block queries.
//! Single constant-tempo cycle; the player segments blocks at loop boundaries.
use super::{
    clip::ClipId,
    model::{InstrumentId, NoteId, Pattern},
    time::{FrameWindow, Tick, TimeBase, TimeError},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EventKind {
    NoteOff,
    Control {
        lane: super::automation::ControlLane,
        value: i16,
    },
    NoteOn {
        velocity: u8,
    },
    PitchRamp {
        from_cents: i16,
        to_cents: i16,
        frames: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScheduledEvent {
    pub sample_offset: u32,
    pub note: NoteId,
    pub instrument: InstrumentId,
    pub pitch: u8,
    pub clip: Option<ClipId>,
    pub initial_pitch_cents: Option<i16>,
    pub kind: EventKind,
    pub expression: super::note_expression::NoteExpression,
}

#[derive(Debug, Clone, Copy)]
struct PreparedEvent {
    frame: u64,
    event: ScheduledEvent,
}

pub struct PreparedPattern {
    events: Vec<PreparedEvent>,
    time_base: TimeBase,
    length_frames: u64,
}

impl PreparedPattern {
    /// Events are quantized to frames once. Minimum duration: one frame.
    /// Recompile outside the audio thread if notes, BPM, or sample rate change.
    pub fn compile(pattern: &Pattern, time_base: TimeBase) -> Result<Self, TimeError> {
        let clock = pattern.tempo_segments();
        let frame_at = |tick: Tick| {
            if clock.is_empty() {
                return time_base.frame_at(tick);
            }
            let units = Pattern::mapped_tick(&clock, tick.0);
            let frame = units * f64::from(time_base.sample_rate()) * 60.
                / (time_base.bpm() * super::time::PPQ as f64);
            if !(0.0..9007199254740992.).contains(&frame) {
                return Err(TimeError::OutOfRange);
            }
            Ok(frame.round() as u64)
        };
        let length_frames = frame_at(pattern.length())?.max(1);
        let mut events = Vec::with_capacity(pattern.notes().len() * 2);
        for note in pattern.notes() {
            let start = frame_at(note.start)?;
            use super::note_expression::Articulation;
            let (gate, velocity) = match note.expression.articulation {
                Articulation::Normal => (note.duration.0, note.velocity),
                Articulation::Staccato => ((note.duration.0 / 2).max(1), note.velocity),
                Articulation::Accent => {
                    (note.duration.0, note.velocity.saturating_add(16).min(127))
                }
            };
            let end = frame_at(Tick(note.start.0 + gate))?.max(start + 1);
            let event = ScheduledEvent {
                sample_offset: 0,
                note: note.id,
                instrument: note.instrument,
                pitch: note.pitch,
                clip: None,
                initial_pitch_cents: note.pitch_curve.points().first().map(|point| point.cents),
                expression: note.expression,
                kind: EventKind::NoteOn { velocity },
            };
            events.push(PreparedEvent {
                frame: start,
                event,
            });
            events.push(PreparedEvent {
                frame: end,
                event: ScheduledEvent {
                    kind: EventKind::NoteOff,
                    ..event
                },
            });
            let mut anchors = Vec::<(u64, i16)>::new();
            for point in note.pitch_curve.points() {
                let fraction = u128::from(point.at);
                let offset = (u128::from(end - start) * fraction + u128::from(u16::MAX / 2))
                    / u128::from(u16::MAX);
                let frame = start + offset as u64;
                if let Some(last) = anchors.last_mut().filter(|last| last.0 == frame) {
                    if frame != start {
                        last.1 = point.cents;
                    }
                } else {
                    anchors.push((frame, point.cents));
                }
            }
            for pair in anchors.windows(2) {
                let (frame, from_cents) = pair[0];
                let (target, to_cents) = pair[1];
                if from_cents != to_cents {
                    events.push(PreparedEvent {
                        frame,
                        event: ScheduledEvent {
                            kind: EventKind::PitchRamp {
                                from_cents,
                                to_cents,
                                frames: target - frame,
                            },
                            ..event
                        },
                    });
                }
            }
        }
        for point in pattern.controls().points() {
            events.push(PreparedEvent {
                frame: frame_at(point.at)?,
                event: ScheduledEvent {
                    sample_offset: 0,
                    note: NoteId(0),
                    instrument: InstrumentId(0),
                    pitch: 0,
                    clip: None,
                    initial_pitch_cents: None,
                    expression: Default::default(),
                    kind: EventKind::Control {
                        lane: point.lane,
                        value: point.value,
                    },
                },
            });
        }
        // Off before Control and On on a retrigger. Ramps start after their On.
        events.sort_by_key(|item| (item.frame, item.event.kind, item.event.note));
        Ok(Self {
            events,
            time_base,
            length_frames,
        })
    }
    pub fn time_base(&self) -> TimeBase {
        self.time_base
    }
    /// Duration of one loop cycle. Never zero, even for one-tick patterns.
    pub fn length_frames(&self) -> u64 {
        self.length_frames
    }
    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    /// Iteration during preparation, before publishing the plan to audio.
    pub fn all_events(&self) -> impl Iterator<Item = (u64, ScheduledEvent)> + '_ {
        self.events.iter().map(|item| (item.frame, item.event))
    }

    /// O(log N + block events) query, without mutating the plan or allocating memory.
    /// Seek does not reconstruct held notes; the host must release voices before jumping.
    pub fn events_in(&self, window: FrameWindow) -> impl Iterator<Item = ScheduledEvent> + '_ {
        let start = self
            .events
            .partition_point(|item| item.frame < window.start());
        self.events[start..]
            .iter()
            .take_while(move |item| item.frame < window.end())
            .map(move |item| ScheduledEvent {
                sample_offset: (item.frame - window.start()) as u32,
                ..item.event
            })
    }
}
