//! Merge ordered VST3 note events and parameter queues without allocating or
//! time-quantizing a point to the start of its host block.
use super::*;
use controller::{MIDI_COUNT, midi_pair};
use lab440_engine::{Engine, PARAMS};

#[derive(Clone, Copy)]
struct Queue<'a> {
    queue: ComRef<'a, IParamValueQueue>,
    id: ParamID,
    index: i32,
    count: i32,
    offset: i32,
    value: f64,
}

impl Queue<'_> {
    fn advance(&mut self) {
        if self.index >= self.count
            || unsafe {
                self.queue
                    .getPoint(self.index, &mut self.offset, &mut self.value)
            } != kResultOk
        {
            self.offset = i32::MAX;
        }
        self.index += 1;
    }

    fn apply(&self, engine: &mut Engine, dirty: &mut bool) {
        if !self.value.is_finite() {
            return;
        }
        let value = self.value.clamp(0., 1.);
        if let Some((ch, cc)) = midi_pair(self.id) {
            let byte = (value * 127.).round() as u8;
            match cc {
                129 => {
                    let bend = (value * 16383.).round() as u16;
                    engine.midi(0xe0 | ch, (bend & 127) as u8, (bend >> 7) as u8);
                }
                128 => engine.midi(0xd0 | ch, byte, 0),
                _ => engine.midi(0xb0 | ch, cc, byte),
            }
        } else if PARAMS.iter().any(|p| p.id == self.id) {
            engine.set_param(self.id, value);
            *dirty = true;
        }
    }
}

fn dispatch(engine: &mut Engine, event: Event) {
    if event.busIndex != 0 {
        return;
    }
    // SAFETY: each event tag selects its matching VST3 payload.
    let (status, channel, key, velocity) = unsafe {
        match event.r#type as Event_::EventTypes {
            Event_::EventTypes_::kNoteOnEvent => {
                let n = event.__field0.noteOn;
                (0x90, n.channel, n.pitch, n.velocity)
            }
            Event_::EventTypes_::kNoteOffEvent => {
                let n = event.__field0.noteOff;
                (0x80, n.channel, n.pitch, n.velocity)
            }
            Event_::EventTypes_::kPolyPressureEvent => {
                let n = event.__field0.polyPressure;
                (0xa0, n.channel, n.pitch, n.pressure)
            }
            _ => return,
        }
    };
    if (0..16).contains(&channel) && (0..128).contains(&key) {
        let value = (velocity.clamp(0., 1.) * 127.).round() as u8;
        engine.midi(
            status | channel as u8,
            key as u8,
            value.max(u8::from(status == 0x90)),
        );
    }
}

pub(crate) unsafe fn run(engine: &mut Engine, data: &mut ProcessData, dirty: &mut bool) -> tresult {
    let frames = data.numSamples;
    if frames < 0 || frames == i32::MAX {
        return kInvalidArgument;
    }
    // A host may flush changes without providing audio buffers.
    let (left, right): (&mut [f32], &mut [f32]) = if frames == 0 {
        (&mut [], &mut [])
    } else {
        if data.symbolicSampleSize != SymbolicSampleSizes_::kSample32 as i32 || data.numOutputs != 1
        {
            return kInvalidArgument;
        }
        let Some(bus) = (unsafe { data.outputs.as_mut() }) else {
            return kInvalidArgument;
        };
        let channels = unsafe { bus.__field0.channelBuffers32 };
        if bus.numChannels != 2 || channels.is_null() {
            return kInvalidArgument;
        }
        let (l, r) = unsafe { (*channels, *channels.add(1)) };
        if l.is_null() || r.is_null() || l == r {
            return kInvalidArgument;
        }
        bus.silenceFlags = 0;
        // Host owns two distinct channels of numSamples float32 words.
        unsafe {
            (
                std::slice::from_raw_parts_mut(l, frames as usize),
                std::slice::from_raw_parts_mut(r, frames as usize),
            )
        }
    };
    if let Some(ctx) = unsafe { data.processContext.as_ref() }
        && ctx.state & ProcessContext_::StatesAndFlags_::kTempoValid as u32 != 0
        && ctx.tempo.is_finite()
        && ctx.tempo > 0.
    {
        engine.set_tempo(ctx.tempo as f32);
    }
    let mut queues = [None; PARAMS.len() + MIDI_COUNT];
    let mut used = 0;
    if let Some(changes) = unsafe { ComRef::from_raw(data.inputParameterChanges) } {
        let count = unsafe { changes.getParameterCount() }.clamp(0, queues.len() as i32);
        for i in 0..count {
            let Some(queue) = (unsafe { ComRef::from_raw(changes.getParameterData(i)) }) else {
                continue;
            };
            let id = unsafe { queue.getParameterId() };
            let mut q = Queue {
                queue,
                id,
                index: 0,
                count: unsafe { queue.getPointCount() }.min(65_536),
                offset: 0,
                value: 0.,
            };
            q.advance();
            queues[used] = Some(q);
            // Apply a preset before simultaneous parameter overrides.
            if id == 0 {
                queues.swap(0, used);
            }
            used += 1;
        }
    }
    let mut events = unsafe { ComRef::from_raw(data.inputEvents) }
        .into_iter()
        .flat_map(|list| {
            let n = unsafe { list.getEventCount() }.clamp(0, 65_536);
            (0..n).filter_map(move |i| {
                let mut e = unsafe { std::mem::zeroed::<Event>() };
                (unsafe { list.getEvent(i, &mut e) } == kResultOk).then_some(e)
            })
        })
        .peekable();

    let mut cursor = 0;
    loop {
        let mut end = frames;
        for q in queues[..used].iter_mut().flatten() {
            while q.offset <= cursor {
                q.apply(engine, dirty);
                q.advance();
            }
            end = end.min(q.offset);
        }
        while let Some(event) = events.next_if(|ev| ev.sampleOffset <= cursor) {
            dispatch(engine, event);
        }
        if let Some(next) = events.peek() {
            end = end.min(next.sampleOffset);
        }
        if cursor == frames {
            break;
        }
        let range = cursor as usize..end as usize;
        engine.render(&mut left[range.clone()], &mut right[range]);
        if end == frames {
            break;
        }
        cursor = end;
    }
    kResultOk
}
