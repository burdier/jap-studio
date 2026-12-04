//! Immutable plan prepared outside the callback; allocation-free block queries.
//! Single constant-tempo cycle; the player segments blocks at loop boundaries.
use super::{
    clip::ClipId,
    model::{InstrumentId, NoteEvent, NoteId, Pattern},
    pitch_curve::PITCH_RANGE_CENTS,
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
        let length_frames = time_base.frame_at(pattern.length())?.max(1);
        let mut events = Vec::with_capacity(pattern.notes().len() * 2);
        let mut slides: Vec<(usize, u64, u64, &NoteEvent)> = pattern
            .notes()
            .iter()
            .enumerate()
            .filter(|(_, note)| note.expression.glide)
            .map(|(idx, note)| {
                let start = time_base.frame_at(note.start)?;
                let end = time_base
                    .frame_at(Tick(note.start.0 + note.duration.0))?
                    .max(start + 1);
                Ok((idx, start, end, note))
            })
            .collect::<Result<Vec<_>, TimeError>>()?;
        slides.sort_by_key(|&(_, start, _, note)| (start, note.id));

        for note in pattern.notes() {
            if note.expression.glide {
                continue;
            }
            let start = time_base.frame_at(note.start)?;
            let end = time_base
                .frame_at(Tick(note.start.0 + note.duration.0))?
                .max(start + 1);
            let host_slides: Vec<_> = slides
                .iter()
                .filter(|&&(_, s_start, _, s_note)| {
                    s_note.instrument == note.instrument && s_start >= start && s_start < end
                })
                .copied()
                .collect();
            let event = ScheduledEvent {
                sample_offset: 0,
                note: note.id,
                instrument: note.instrument,
                pitch: note.pitch,
                clip: None,
                initial_pitch_cents: note.pitch_curve.points().first().map(|point| point.cents),
                expression: note.expression,
                kind: EventKind::NoteOn {
                    velocity: note.velocity,
                },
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
            if !host_slides.is_empty() {
                let _ = start;
                emit_slide_ramps(&mut events, event, end, &host_slides);
                continue;
            }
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
                frame: time_base.frame_at(point.at)?,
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

fn emit_slide_ramps(
    events: &mut Vec<PreparedEvent>,
    host_event: ScheduledEvent,
    host_end: u64,
    host_slides: &[(usize, u64, u64, &NoteEvent)],
) {
    let mut current_cents = host_event.initial_pitch_cents.unwrap_or(0);
    for (index, &(_, s_start, s_end, s_note)) in host_slides.iter().enumerate() {
        let next_start = host_slides
            .get(index + 1)
            .map_or(host_end, |next| next.1.min(host_end));
        let clamp_end = s_end.min(next_start);
        if clamp_end <= s_start {
            continue;
        }
        let target_cents = ((i16::from(s_note.pitch) - i16::from(host_event.pitch)) * 100)
            .clamp(-PITCH_RANGE_CENTS, PITCH_RANGE_CENTS);
        let full_frames = (s_end - s_start).max(1);
        let actual_frames = clamp_end - s_start;
        let reached_cents = if actual_frames >= full_frames {
            target_cents
        } else {
            let delta = i64::from(target_cents - current_cents);
            current_cents
                + ((delta * actual_frames as i64 + (full_frames as i64 / 2)) / full_frames as i64)
                    as i16
        };
        if current_cents != reached_cents {
            events.push(PreparedEvent {
                frame: s_start,
                event: ScheduledEvent {
                    kind: EventKind::PitchRamp {
                        from_cents: current_cents,
                        to_cents: reached_cents,
                        frames: actual_frames,
                    },
                    ..host_event
                },
            });
            current_cents = reached_cents;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{note_expression::NoteProperty, time::PPQ};

    #[test]
    fn slide_note_glides_host_without_triggering_second_note_on() {
        let instrument = InstrumentId(1);
        let mut pattern = Pattern::new(Tick(4 * PPQ)).unwrap();
        let host = pattern
            .add_note(instrument, Tick(0), Tick(3 * PPQ), 71, 110)
            .unwrap();
        let slide1 = pattern
            .add_note(instrument, Tick(PPQ), Tick(PPQ / 2), 74, 100)
            .unwrap();
        let slide2 = pattern
            .add_note(instrument, Tick(2 * PPQ), Tick(PPQ / 2), 83, 100)
            .unwrap();
        pattern
            .set_note_property(slide1, NoteProperty::Glide, 1)
            .unwrap();
        pattern
            .set_note_property(slide2, NoteProperty::Glide, 1)
            .unwrap();

        let base = TimeBase::new(48_000, 120.0).unwrap();
        let plan = PreparedPattern::compile(&pattern, base).unwrap();
        let all: Vec<_> = plan.all_events().collect();

        // Only the host emits NoteOn/NoteOff; slide notes never retrigger.
        let ons: Vec<_> = all
            .iter()
            .filter(|(_, e)| matches!(e.kind, EventKind::NoteOn { .. }))
            .collect();
        assert_eq!(ons.len(), 1);
        assert_eq!(ons[0].1.note, host);

        let ramps: Vec<_> = all
            .iter()
            .filter_map(|(f, e)| match e.kind {
                EventKind::PitchRamp {
                    from_cents,
                    to_cents,
                    frames,
                } => Some((*f, e.note, from_cents, to_cents, frames)),
                _ => None,
            })
            .collect();
        assert_eq!(
            ramps,
            vec![
                (24_000, host, 0, 300, 12_000),
                (48_000, host, 300, 1200, 12_000),
            ]
        );
    }

    #[test]
    fn orphan_slide_note_stays_silent() {
        let instrument = InstrumentId(1);
        let mut pattern = Pattern::new(Tick(2 * PPQ)).unwrap();
        let orphan = pattern
            .add_note(instrument, Tick(0), Tick(PPQ / 2), 74, 100)
            .unwrap();
        pattern
            .set_note_property(orphan, NoteProperty::Glide, 1)
            .unwrap();
        let plan =
            PreparedPattern::compile(&pattern, TimeBase::new(48_000, 120.0).unwrap()).unwrap();
        assert_eq!(plan.event_count(), 0);
    }
}
