//! Bounded Lab 440 read-ahead for scheduled playback. A worker can use the
//! gap between device callbacks. Only the audio thread commits a slice, after
//! matching its exact events. Live input always takes precedence.
use super::{NativeSynthEngine as Engine, scheduled};
use elevate::devices::synth::SynthEngineKind;
use elevate::musical::{
    arrangement_midi::PreparedMidiArrangement,
    model::InstrumentId,
    scheduler::{EventKind, ScheduledEvent},
    time::FrameWindow,
};
use lab440_engine::audio::synth::{Checkpoint, WorkerSlot};
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, Thread},
};

static READERS: AtomicUsize = AtomicUsize::new(0);
const SLICE: usize = 256;
const STEPS: usize = 16;
const EVENTS: usize = 256;

struct Slice {
    state: Checkpoint,
    audio: [[f32; 2]; SLICE],
    events: std::ops::Range<usize>,
}
impl Slice {
    fn new(sr: u32) -> Self {
        Self {
            state: Checkpoint::new(sr),
            audio: [[0.; 2]; SLICE],
            events: 0..0,
        }
    }
}

struct Batch {
    engine: Box<Engine>,
    slices: Vec<Slice>,
    events: Vec<ScheduledEvent>,
    count: usize,
}
impl Batch {
    fn run(&mut self, cancel: &AtomicBool) {
        let s = &mut self.engine;
        for part in self.slices.iter_mut().take(self.count) {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let mut l = [0.; SLICE];
            let mut r = l;
            let mut pos = 0;
            for &event in &self.events[part.events.clone()] {
                let end = event.sample_offset as usize;
                if end > pos {
                    s.render(&mut l[pos..end], &mut r[pos..end]);
                    pos = end;
                }
                if matches!(event.kind, EventKind::Control { .. })
                    || event.expression.plays(event.note, 0)
                {
                    scheduled(s, event);
                }
            }
            s.render(&mut l[pos..], &mut r[pos..]);
            for (out, (x, y)) in part.audio.iter_mut().zip(l.into_iter().zip(r)) {
                *out = [x, y];
            }
            part.state.save(s);
        }
    }
}

pub(crate) struct Ahead {
    tx: Producer<Box<Batch>>,
    rx: Consumer<Box<Batch>>,
    buffer: Option<Box<Batch>>,
    next: Option<u64>,
    index: usize,
    worker: Thread,
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
}
impl Drop for Ahead {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.cancelled.store(true, Ordering::Relaxed);
        self.worker.unpark();
    }
}
impl Ahead {
    pub(crate) fn new(live: &Engine) -> Option<Self> {
        if live.has_lab_tail_fx()
            || live.params().engine != SynthEngineKind::Lab440
            || thread::available_parallelism().ok()?.get() < 2
        {
            return None;
        }
        let slot = WorkerSlot::claim(&READERS)?;
        let (tx, mut incoming) = RingBuffer::<Box<Batch>>::new(1);
        let (mut done, rx) = RingBuffer::new(1);
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let cancel = cancelled.clone();
        let batch = Box::new(Batch {
            engine: Box::new(live.shadow()),
            slices: (0..STEPS).map(|_| Slice::new(live.sample_rate())).collect(),
            events: Vec::with_capacity(EVENTS),
            count: 0,
        });
        let handle = thread::Builder::new()
            .name("lab-next".into())
            .spawn(move || {
                let _slot = slot;
                while !quit.load(Ordering::Acquire) {
                    if let Ok(mut job) = incoming.pop() {
                        job.run(&cancel);
                        if done.push(job).is_err() {
                            break;
                        }
                    } else {
                        thread::park();
                    }
                }
            })
            .ok()?;
        Some(Self {
            tx,
            rx,
            buffer: Some(batch),
            next: None,
            index: 0,
            worker: handle.thread().clone(),
            stop,
            cancelled,
        })
    }

    pub(crate) fn invalidate(&mut self) {
        self.next = None;
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(crate) fn submit(
        &mut self,
        s: &Engine,
        plan: &PreparedMidiArrangement,
        id: InstrumentId,
        at: u64,
        len: usize,
    ) {
        self.invalidate();
        if s.has_lab_tail_fx()
            || s.params().engine != SynthEngineKind::Lab440
            || len < SLICE
            || len > SLICE * STEPS
            || !len.is_multiple_of(SLICE)
            || (at != 0 && s.active_voices() < 4)
        {
            return;
        }
        if self.buffer.is_none() {
            self.buffer = self.rx.pop().ok();
        }
        let Some(batch) = self.buffer.as_mut() else {
            return;
        };
        batch.events.clear();
        batch.count = len / SLICE;
        for (i, part) in batch.slices.iter_mut().take(batch.count).enumerate() {
            let Ok(window) = FrameWindow::new(at.saturating_add((i * SLICE) as u64), SLICE as u32)
            else {
                return;
            };
            let start = batch.events.len();
            for routed in plan.events_in(window) {
                if routed.instrument != id || batch.events.len() == EVENTS {
                    return;
                }
                if let EventKind::Control { lane, value } = routed.event.kind {
                    let (cmd, key, _) = lane.midi(value);
                    // Only InstrumentVoice knows if a live pedal overrides the
                    // clip and which pedals the next loop boundary must lift.
                    if cmd & 0xf0 == 0xb0 && matches!(key, 64 | 102..=113) {
                        return;
                    }
                }
                batch.events.push(routed.event);
            }
            part.events = start..batch.events.len();
        }
        if at == 0 && batch.events.is_empty() && s.active_voices() == 0 {
            return;
        }
        let shadow = &mut batch.engine;
        shadow.sync_lab_controls(s);
        batch.slices[0].state.save(s);
        batch.slices[0].state.restore(shadow);
        self.cancelled.store(false, Ordering::Relaxed);
        if let Some(job) = self.buffer.take() {
            if let Err(PushError::Full(job)) = self.tx.push(job) {
                self.buffer = Some(job);
                return;
            }
            self.index = 0;
            self.next = Some(at);
            self.worker.unpark();
        }
    }

    pub(crate) fn take(
        &mut self,
        s: &mut Engine,
        plan: &PreparedMidiArrangement,
        id: InstrumentId,
        at: u64,
        out: &mut [[f32; 2]],
    ) -> bool {
        if self.next.is_none() {
            return false;
        }
        if s.has_lab_tail_fx() || self.next != Some(at) || out.len() != SLICE {
            self.invalidate();
            return false;
        }
        if self.buffer.is_none() {
            self.buffer = self.rx.pop().ok();
        }
        let Some(batch) = self.buffer.as_ref() else {
            self.invalidate();
            return false;
        };
        let part = &batch.slices[self.index];
        let Ok(window) = FrameWindow::new(at, SLICE as u32) else {
            self.invalidate();
            return false;
        };
        let mut iter = plan.events_in(window);
        for &event in &batch.events[part.events.clone()] {
            if !iter
                .next()
                .is_some_and(|e| e.instrument == id && e.event == event)
            {
                self.invalidate();
                return false;
            }
        }
        if iter.next().is_some() {
            self.invalidate();
            return false;
        }
        part.state.restore(s);
        out.copy_from_slice(&part.audio);
        self.index += 1;
        self.next = if self.index < batch.count {
            at.checked_add(SLICE as u64)
        } else {
            None
        };
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::{
        devices::lab440 as lab,
        musical::{
            automation::ControlLane,
            clip::MidiClip,
            model::Pattern,
            time::{PPQ, Tick},
            track::DEMO_TRACKS,
        },
    };

    const ID: InstrumentId = InstrumentId(3);
    fn plan(pitch: u8) -> PreparedMidiArrangement {
        plan_with_control(pitch, None)
    }
    fn plan_with_control(pitch: u8, cc: Option<(u8, i16)>) -> PreparedMidiArrangement {
        let mut tracks = DEMO_TRACKS;
        tracks[0].instrument = Some(ID);
        let mut pat = Pattern::new(Tick(2 * PPQ)).unwrap();
        pat.add_note(ID, Tick(14), Tick(PPQ), pitch, 117).unwrap();
        if let Some((controller, value)) = cc {
            pat.set_control(ControlLane::Cc(controller), Tick(16), value)
                .unwrap();
        }
        PreparedMidiArrangement::compile(
            &[MidiClip::new("Chord", 0, 0., pat)],
            &tracks,
            48000,
            120.,
        )
        .unwrap()
    }
    #[test]
    fn a_pedal_in_a_later_slice_keeps_the_batch_on_the_live_path() {
        let mut live = chord(false);
        let Some(mut ahead) = Ahead::new(&live) else {
            return;
        };
        let mut out = [[0.; 2]; SLICE];
        for (cc, value, expected) in [(1, 64, true), (64, 127, false), (64, 0, false)] {
            let plan = plan_with_control(75, Some((cc, value)));
            let second = FrameWindow::new(SLICE as u64, SLICE as u32).unwrap();
            assert!(plan.events_in(second).any(|e| {
                e.event.kind
                    == EventKind::Control {
                        lane: ControlLane::Cc(cc),
                        value,
                    }
            }));
            ahead.submit(&live, &plan, ID, 0, 2 * SLICE);
            finish(&mut ahead);
            assert_eq!(ahead.take(&mut live, &plan, ID, 0, &mut out), expected);
        }
    }
    fn chord(parallel: bool) -> Engine {
        let mut p = lab::preset(0);
        p.set_param(lab::UNISON, 1. / 3.);
        let mut engine = Engine::new(p, 48000);
        if !parallel {
            engine = engine.shadow();
        }
        for i in 0..6 {
            engine.note_on(52 + 3 * i, 98, 0.);
        }
        engine
    }
    fn finish(a: &mut Ahead) {
        // Test harness only. Production polls once and immediately falls back.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while a.buffer.is_none() {
            a.buffer = a.rx.pop().ok();
            assert!(std::time::Instant::now() < until);
            thread::yield_now();
        }
    }
    #[test]
    fn medianoche_prepares_single_unison_with_no_pair_helpers() {
        if thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
            return;
        }
        let p = lab::preset(lab::MEDIANOCHE);
        assert_eq!(lab::LabPatch::from_params(&p).unison, 1);
        let mut live = Engine::new(p.clone(), 48000);
        let mut direct = Engine::new(p, 48000);
        assert!(!live.has_overlap_helper());
        let mut ahead = Ahead::new(&live).expect("single unison must allow scheduled playback");
        let plan = plan(75);
        for engine in [&mut live, &mut direct] {
            for note in [58, 63, 66, 70, 75, 78] {
                engine.note_on(note, 100, 0.);
            }
        }
        ahead.submit(&live, &plan, ID, 0, 1024);
        finish(&mut ahead);
        for i in 0..4 {
            let at = i * SLICE as u64;
            let mut out = [[0.; 2]; SLICE];
            assert!(ahead.take(&mut live, &plan, ID, at, &mut out));
            let mut l = [0.; SLICE];
            let mut r = l;
            let mut start = 0;
            for ev in plan.events_in(FrameWindow::new(at, SLICE as u32).unwrap()) {
                let end = ev.event.sample_offset as usize;
                direct.render(&mut l[start..end], &mut r[start..end]);
                scheduled(&mut direct, ev.event);
                start = end;
            }
            direct.render(&mut l[start..], &mut r[start..]);
            for j in 0..SLICE {
                assert_eq!(out[j].map(f32::to_bits), [l[j].to_bits(), r[j].to_bits()]);
            }
        }
        let render = |engine: &mut Engine| {
            engine.note_off(63);
            engine.midi(0xe0, 0, 81);
            let mut l = [0.; SLICE];
            let mut r = l;
            engine.render(&mut l, &mut r);
            (l.map(f32::to_bits), r.map(f32::to_bits))
        };
        assert_eq!(render(&mut live), render(&mut direct));
    }

    #[test]
    fn changed_second_slice_retains_first_slice_state_and_discards_future() {
        let mut live = chord(true);
        let mut reference = chord(false);

        let Some(mut ahead) = Ahead::new(&live) else {
            return;
        };
        let first = plan(70);
        let edited = plan(71);
        ahead.submit(&live, &first, ID, 0, 1024);
        finish(&mut ahead);
        let mut out = [[0.; 2]; SLICE];
        assert!(ahead.take(&mut live, &first, ID, 0, &mut out));
        let mut l = [0.; SLICE];
        let mut r = l;
        reference.render(&mut l, &mut r);
        for i in 0..SLICE {
            assert_eq!(out[i], [l[i], r[i]]);
        }
        assert!(!ahead.take(&mut live, &edited, ID, 256, &mut out));
        assert!(!ahead.take(&mut live, &first, ID, 256, &mut out));
        for s in [&mut live, &mut reference] {
            s.note_off(52);
            s.midi(0xe0, 0, 75);
            s.note_on(71, 117, 0.);
        }
        let mut x = l;
        let mut y = r;
        live.render(&mut x, &mut y);
        reference.render(&mut l, &mut r);
        assert_eq!((x, y), (l, r));
        assert_eq!(live.lfo_trace().read(1.), reference.lfo_trace().read(1.));
        ahead.submit(&live, &first, ID, 512, 512);
        ahead.invalidate();
        finish(&mut ahead);
        assert!(!ahead.take(&mut live, &first, ID, 512, &mut out));
    }
}
