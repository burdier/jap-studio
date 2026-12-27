//! Render independent notes or pairs alongside the main audio thread.
//! Each worker has two scratch buffers for an early checkpoint and the tail.
//! A late result is only recycled, never mixed into a later block.
use super::super::super::lfo_scope::Probe;
use super::super::WorkerSlot;
use super::*;
use rtrb::{Consumer, Producer, PushError, RingBuffer};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread::{self, Thread},
};

const LIMIT: usize = 512;
const NOTES: usize = 2;
const MAX_WORKERS: usize = 4;
type Frame = [(f32, f32); NOTES];
struct Job {
    start: usize,
    voices: Vec<Voice>,
    width: usize,
    patch: LabPatch,
    plan: Option<QuadPlan>,
    manager: Member,
    controls: [f32; 5],
    len: usize,
    out: [Frame; LIMIT],
    tap: Option<usize>,
    trace: [Option<[f32; 2]>; LIMIT],
}

impl Job {
    fn run(&mut self, cancelled: &AtomicBool) {
        let [bend, wheel, slew, fade, touch] = self.controls;
        let voices = &mut self.voices[..self.width];
        let mut render = Render::new(
            &self.patch,
            self.plan,
            voices,
            self.manager,
            bend,
            wheel,
            slew,
            fade,
            touch,
        );
        for i in self.start..self.len {
            if i % 16 == 0 && cancelled.load(Ordering::Relaxed) {
                return;
            }
            let row = &mut self.out[i];
            *row = [(0., 0.); NOTES];
            if let Some(plan) = &self.plan
                && voices.len() == NOTES
                && matches!(self.patch.unison, 2 | 3)
                && voices
                    .iter()
                    .all(|v| v.active && ready(v, self.patch.unison))
            {
                let (a, b) = voices.split_at_mut(1);
                let xy = if self.patch.unison == 2 {
                    render.duo(plan, &mut a[0], &mut b[0])
                } else {
                    render.pair(plan, &mut a[0], &mut b[0])
                };
                render.mix(0, &mut a[0], xy[0], &mut row[0]);
                render.mix(1, &mut b[0], xy[1], &mut row[1]);
            } else {
                for (j, v) in voices.iter_mut().enumerate() {
                    if v.active {
                        render.one(j, v, &mut row[j]);
                    }
                }
            }
            if let Some(k) = self.tap {
                self.trace[i] = voices[k].circuit.units[0]
                    .probe_lfo()
                    .filter(|_| voices[k].active);
            }
        }
    }
}

// Preserve each detuned circuit and the exact instant a release finishes.
fn history(to: &mut Voice, from: &Voice, n: usize) {
    to.circuit.units[..n].copy_from_slice(&from.circuit.units[..n]);
    to.active = from.active;
    to.stage = from.stage;
    to.env = from.env;
    to.circuit.pan = from.circuit.pan;
    to.circuit.levels = from.circuit.levels;
    to.mpe_ramp = from.mpe_ramp;
    to.mpe_cents = from.mpe_cents;
}

fn snapshot(to: &mut Voice, v: &Voice, n: usize) {
    history(to, v, n);
    to.channel = v.channel;
    to.note_id = v.note_id;
    to.velocity = v.velocity;
    to.pan = v.pan;
    to.mpe_pressure = v.mpe_pressure;
    to.mpe_slide = v.mpe_slide;
}
static POOLS: AtomicUsize = AtomicUsize::new(0);
pub(in crate::audio::synth) struct Helper {
    _slot: WorkerSlot,
    pool: Vec<Worker>,
}

struct Worker {
    tx: Producer<[Box<Job>; 2]>,
    rx: Consumer<Box<Job>>,
    spare: [Option<Box<Job>>; 2],
    worker: Thread,
    handle: Option<thread::JoinHandle<()>>,
    stop: Arc<AtomicBool>,
    cancelled: Arc<AtomicBool>,
    ids: [usize; NOTES],
    width: usize,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.unpark();
    }
}

impl Worker {
    fn new<G: 'static>(enter: fn() -> G) -> Option<Self> {
        let (tx, mut incoming) = RingBuffer::<[Box<Job>; 2]>::new(1);
        let (mut done, rx) = RingBuffer::new(2);
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        let spare = std::array::from_fn(|_| {
            Some(Box::new(Job {
                start: 0,
                width: NOTES,
                voices: (0..NOTES).map(|_| Voice::new(1)).collect(),
                patch: LabPatch::default(),
                plan: None,
                manager: Member::default(),
                controls: [0.; 5],
                len: 0,
                out: [[(0., 0.); NOTES]; LIMIT],
                tap: None,
                trace: [None; LIMIT],
            }))
        });
        let handle = thread::Builder::new()
            .name("lab-chord".into())
            .spawn(move || {
                let _guard = enter();
                while !quit.load(Ordering::Acquire) {
                    if let Ok([mut job, mut tail]) = incoming.pop() {
                        // Publish an intermediate state so that a slow core need
                        // not finish the entire slice to contribute useful work.
                        let len = job.len;
                        // An independent four-copy key can be resumed at any
                        // frame. Publish its first half before a busy core
                        // risks losing the whole slice to callback fallback.
                        job.len = if job.patch.unison == COPIES {
                            len / 2
                        } else {
                            len * 3 / 4
                        };
                        job.run(&cancel);
                        tail.start = job.len;
                        tail.width = job.width;
                        tail.len = len;
                        tail.patch = job.patch;
                        tail.plan = job.plan;
                        tail.controls = job.controls;
                        tail.manager = job.manager;
                        tail.tap = job.tap;
                        for (to, v) in tail.voices.iter_mut().zip(&job.voices[..job.width]) {
                            snapshot(to, v, job.patch.unison);
                        }
                        if done.push(job).is_err() {
                            break;
                        }
                        tail.run(&cancel);
                        if done.push(tail).is_err() {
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
            spare,
            worker: handle.thread().clone(),
            handle: Some(handle),
            stop,
            cancelled,
            ids: [0; NOTES],
            width: NOTES,
        })
    }

    fn submit(
        &mut self,
        render: &Render<'_>,
        plan: Option<QuadPlan>,
        voices: &[Voice],
        ids: &[usize],
        len: usize,
        tap: Option<usize>,
    ) -> bool {
        // Both boxes must return before issuing a new request. This also
        // discards stale results without releasing any heap storage here.
        let Some(mut job) = self.spare[0].take().or_else(|| self.rx.pop().ok()) else {
            return false;
        };
        let Some(tail) = self.spare[1].take().or_else(|| self.rx.pop().ok()) else {
            self.spare[0] = Some(job);
            return false;
        };
        job.start = 0;
        debug_assert!((1..=NOTES).contains(&ids.len()));
        self.width = ids.len();
        self.ids[..self.width].copy_from_slice(ids);
        job.width = self.width;
        for (to, &k) in job.voices.iter_mut().zip(ids) {
            let v = &voices[k];
            snapshot(to, v, render.patch.unison);
        }
        job.len = len;
        job.plan = plan;
        job.patch = *render.patch;
        job.manager = render.manager;
        job.controls = [
            render.bend,
            render.wheel,
            render.slew,
            render.fade,
            render.touch,
        ];
        job.tap = tap.and_then(|i| ids.iter().position(|&k| k == i));

        // No second job can be in flight when we own the scratch buffer.
        self.cancelled.store(false, Ordering::Relaxed);
        if let Err(PushError::Full(job)) = self.tx.push([job, tail]) {
            self.spare = job.map(Some);
            return false;
        }
        self.worker.unpark();
        true
    }
    fn mix(
        &mut self,
        render: &mut Render<'_>,
        voices: &mut [Voice],
        left: &mut [f32],
        right: &mut [f32],
        tap: Option<usize>,
        probe: &mut Probe,
    ) {
        let ids = &self.ids[..self.width];
        let trailing = tap.is_some_and(|k| ids.contains(&k));
        // At most two polls. The head and tail are published in that order.
        // A miss is recovered immediately from the latest complete state.
        let mut completed = 0;
        for spare in &mut self.spare {
            let Ok(job) = self.rx.pop() else { break };
            for (i, (l, r)) in left
                .iter_mut()
                .zip(right.iter_mut())
                .enumerate()
                .take(job.len)
                .skip(job.start)
            {
                for &(x, y) in &job.out[i][..self.width] {
                    *l += x;
                    *r += y;
                }
                if trailing && let Some(x) = job.trace[i] {
                    probe.push(x);
                }
            }
            completed = job.len;
            *spare = Some(job);
        }
        if let Some(job) = self.spare[1].as_ref().or(self.spare[0].as_ref()) {
            for (from, &k) in job.voices.iter().zip(ids) {
                history(&mut voices[k], from, job.patch.unison);
            }
        }
        if completed < left.len().min(right.len()) {
            self.cancelled.store(true, Ordering::Relaxed);
            render.active = ids
                .iter()
                .filter(|&&k| voices[k].active)
                .fold(0u32, |mask, &k| mask | (1 << k));
            for (l, r) in left.iter_mut().zip(right).skip(completed) {
                (*l, *r) = render.accumulate(voices, (*l, *r));
                if trailing
                    && let Some(i) = tap
                    && voices[i].active
                    && let Some(x) = voices[i].circuit.units[0].probe_lfo()
                {
                    probe.push(x);
                }
            }
        }
    }
}

impl Helper {
    // A host can unload the plugin immediately after destroy. This runs
    // off the audio thread, only for the external plugin lifecycle.
    pub(in crate::audio::synth) fn shutdown(&mut self) {
        for w in &self.pool {
            w.stop.store(true, Ordering::Release);
            w.cancelled.store(true, Ordering::Relaxed);
            w.worker.unpark();
        }
        for w in &mut self.pool {
            if let Some(join) = w.handle.take() {
                let _ = join.join();
            }
        }
    }

    pub(in crate::audio::synth) fn new<G: 'static>(enter: fn() -> G) -> Option<Self> {
        let cpus = thread::available_parallelism().ok()?.get();
        let n = (cpus / 2).saturating_sub(1).min(MAX_WORKERS);
        if n == 0 {
            return None;
        }
        let slot = WorkerSlot::claim(&POOLS)?;
        let pool: Vec<_> = (0..n).map_while(|_| Worker::new(enter)).collect();
        (!pool.is_empty()).then_some(Self { pool, _slot: slot })
    }

    #[allow(clippy::too_many_arguments)]
    pub(in crate::audio::synth::performance) fn render(
        &mut self,
        render: &mut Render<'_>,
        voices: &mut [Voice],
        left: &mut [f32],
        right: &mut [f32],
        tap: Option<usize>,
        probe: &mut Probe,
    ) -> bool {
        let count = render.active.count_ones();
        let len = left.len().min(right.len());
        let independent = render.patch.unison == COPIES;
        let min_keys = if independent { 4 } else { 6 };
        if count < min_keys || !(64..=LIMIT).contains(&len) {
            return false;
        }
        let plan = render.plan;
        // In four-copy mode each key is self-contained. It may end mid-job,
        // even while the other key holds its envelope or changes pitch.
        if render.patch.unison != COPIES {
            let n = render.patch.unison;
            if !matches!(n, 2 | 3) || plan.is_none() {
                return false;
            }
            // For paired notes, a retiring key would regroup subsequent lanes.
            if voices.iter().filter(|v| v.active).any(|v| {
                v.stage == EnvStage::StealFade
                    || v.env <= 0.
                    || !ready(v, n)
                    || v.circuit.units[..n]
                        .iter()
                        .any(|u| !u.stable_block(v.stage == EnvStage::Release, render.patch, len))
            }) {
                return false;
            }
        }
        // Peel keys from the end without changing the order of the mix.
        // Keep three local keys to cover the wake-up of a two-key helper.
        // Only four-copy patches can send an isolated key: shorter unisons
        // must retain their paired SIMD grouping.
        let mut prefix = render.active;
        // An outstanding tail only disqualifies its owner. Keep trying the
        // same pair on other ready helpers, then mix in reverse dispatch order.
        let mut started = 0u8;
        for (slot, worker) in self.pool.iter_mut().enumerate() {
            let width = match prefix.count_ones() {
                5.. => NOTES,
                4 if independent => 1,
                _ => break,
            };
            let mut next = prefix;
            let mut ids = [0usize; NOTES];
            for id in ids[..width].iter_mut().rev() {
                let index = 31 - next.leading_zeros();
                next &= !(1 << index);
                *id = index as usize;
            }
            if worker.submit(render, plan, voices, &ids[..width], len, tap) {
                prefix = next;
                started |= 1 << slot;
            }
        }
        if started == 0 {
            return false;
        }
        let trailing = tap.is_some_and(|k| prefix & (1 << k) == 0);
        render.active = prefix;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            (*l, *r) = render.sample(voices);
            if !trailing
                && let Some(i) = tap
                && voices[i].active
                && let Some(x) = voices[i].circuit.units[0].probe_lfo()
            {
                probe.push(x);
            }
        }
        // Consume in note order, including fallback on an unavailable worker.
        for (slot, worker) in self.pool.iter_mut().enumerate().rev() {
            if started & (1 << slot) != 0 {
                worker.mix(render, voices, left, right, tap, probe);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::synth::NativeSynthEngine;
    use crate::devices::lab440 as lab;

    fn chord() -> NativeSynthEngine {
        chord_with(12, 2)
    }

    fn chord_with(keys: u8, copies: u8) -> NativeSynthEngine {
        let mut p = lab::preset(0);
        p.set_param(lab::MPE, 1.);
        p.set_param(lab::UNISON, f32::from(copies - 1) / 3.);
        let mut graph = super::super::tests::wired();
        graph.disconnect(lab::graph::Node::Vco3, lab::graph::Input::Mix);
        lab::matrix::store_graph(&mut p.lab, graph);
        let mut engine = NativeSynthEngine::new(p, 48000);
        for i in 1..=keys {
            engine.midi(0x90 | i, 29 + 5 * i, 60 + 5 * i);
            engine.midi(0xe0 | i, 7 * i, 60 + i);
            engine.midi(0xb0 | i, 74, 8 * i);
            engine.midi(0xd0 | i, 10 * i, 0);
        }
        engine
    }

    #[test]
    fn small_four_copy_chords_preserve_voice_order_and_probe() {
        static TEST_POOL: AtomicUsize = AtomicUsize::new(0);
        for keys in 4..=6 {
            let mut live = chord_with(keys, 4);
            let mut serial = chord_with(keys, 4);
            serial.overlap = None;
            live.overlap = Some(Helper {
                pool: vec![Worker::new(|| ()).unwrap(), Worker::new(|| ()).unwrap()],
                _slot: WorkerSlot::claim(&TEST_POOL).unwrap(),
            });
            for (block, len) in [255, 128, 512, 96, 256, 17].into_iter().enumerate() {
                for engine in [&mut live, &mut serial] {
                    match block {
                        1 => engine.midi(0xe0 | keys, 11, 69),
                        2 => engine.midi(0x80 | keys, 29 + 5 * keys, 0),
                        3 => engine.midi(0x97, 71, 100),
                        _ => {}
                    }
                }
                let (mut l, mut r, mut x, mut y) = ([0.; 512], [0.; 512], [0.; 512], [0.; 512]);
                live.render(&mut l[..len], &mut r[..len]);
                serial.render(&mut x[..len], &mut y[..len]);
                assert_eq!(l.map(f32::to_bits), x.map(f32::to_bits));
                assert_eq!(r.map(f32::to_bits), y.map(f32::to_bits));
                assert_eq!(live.lfo_trace().read(1.), serial.lfo_trace().read(1.));
                if block == 0 {
                    let pool = &live.overlap.as_ref().unwrap().pool;
                    match keys {
                        4 => assert_eq!(&pool[0].ids[..pool[0].width], &[3]),
                        5 => assert_eq!(&pool[0].ids[..pool[0].width], &[3, 4]),
                        _ => {
                            assert_eq!(&pool[0].ids[..pool[0].width], &[4, 5]);
                            assert_eq!(&pool[1].ids[..pool[1].width], &[3]);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_busy_first_worker_does_not_disable_other_workers_or_change_the_mix() {
        // Nine keys with three copies used to bypass all helpers entirely.
        let mut live = chord_with(9, 3);
        let mut serial = chord_with(9, 3);
        serial.overlap = None;
        // Keep the first worker's buffers out of circulation. This simulates
        // a late OS wake without sleeping or relying on a particular core count.
        static TEST_POOL: AtomicUsize = AtomicUsize::new(0);
        let mut workers = vec![Worker::new(|| ()).unwrap(), Worker::new(|| ()).unwrap()];
        let buffers = std::mem::take(&mut workers[0].spare);
        live.overlap = Some(Helper {
            pool: workers,
            _slot: WorkerSlot::claim(&TEST_POOL).unwrap(),
        });
        for block in 0..4 {
            let mut l = [0.; 128];
            let mut r = l;
            let mut x = l;
            let mut y = l;
            live.render(&mut l, &mut r);
            serial.render(&mut x, &mut y);
            assert_eq!(l.map(f32::to_bits), x.map(f32::to_bits));
            assert_eq!(r.map(f32::to_bits), y.map(f32::to_bits));
            if block == 0 {
                let pool = &live.overlap.as_ref().unwrap().pool;
                assert_eq!(pool[1].ids, [7, 8]);
                assert!(pool[0].spare.iter().all(Option::is_none));
            }
        }
        live.overlap.as_mut().unwrap().pool[0].spare = buffers;
    }

    #[test]
    fn live_bank_change_with_held_notes_matches_serial_even_when_copies_fade() {
        let mut a = NativeSynthEngine::new_live(lab::preset(lab::MEDIANOCHE), 48000);
        let mut b = a.shadow();
        let mut patch = lab::preset(0);
        let mut graph = super::super::tests::wired();
        graph
            .connect(lab::graph::Node::Lfo, lab::graph::Input::Resonance, 0.17)
            .unwrap();
        lab::matrix::store_graph(&mut patch.lab, graph);
        patch.set_param(lab::UNISON, 1.);
        for step in 0..40 {
            let len = [128, 256, 96, 512, 17, 255][step % 6];
            let mut pair = [[0.; 512]; 4];
            for (i, engine) in [&mut a, &mut b].into_iter().enumerate() {
                match step {
                    0 => {
                        for note in 52..63 {
                            engine.midi(0x90, note, 88);
                        }
                    }
                    2 => {
                        for (id, val) in patch.all_param_pairs() {
                            engine.control_param(id, val);
                        }
                    }
                    7 => engine.midi(0xe0, 65, 72),
                    11 => engine.control_param(lab::UNISON, 0.),
                    13 => engine.control_param(lab::UNISON, 1.),
                    17 => {
                        for note in 54..63 {
                            engine.midi(0x80, note, 0);
                        }
                    }
                    20 => {
                        for note in 63..82 {
                            engine.midi(0x90, note, 98);
                        }
                    }
                    24 => engine.midi(0xb0, 123, 0),
                    _ => {}
                }
                let (l, r) = pair.split_at_mut(2);
                engine.render(&mut l[i][..len], &mut r[i][..len]);
            }
            assert_eq!(
                pair[0].map(f32::to_bits),
                pair[1].map(f32::to_bits),
                "left {step}"
            );
            assert_eq!(
                pair[2].map(f32::to_bits),
                pair[3].map(f32::to_bits),
                "right {step}"
            );
            assert_eq!(a.lfo_trace().read(1.), b.lfo_trace().read(1.));
        }
    }

    #[test]
    fn late_job_is_discarded_across_bends_and_note_offs() {
        let mut a = chord();
        let mut b = chord();
        b.overlap = None;
        let Some(helper) = a.overlap.as_mut().map(|h| &mut h.pool[0]) else {
            return;
        };
        // Hold the request until after the main thread has rendered its fallback.
        let (tx, mut delayed) = RingBuffer::new(1);
        let (mut stale, rx) = RingBuffer::new(2);
        let mut original = Some((
            std::mem::replace(&mut helper.tx, tx),
            std::mem::replace(&mut helper.rx, rx),
        ));
        let mut x = [0.; 256];
        let mut y = x;
        let mut l = x;
        let mut r = x;
        for n in 0..20 {
            for e in [&mut a, &mut b] {
                e.midi(0xec, 22, 54 + n);
                if n == 8 {
                    e.midi(0x8c, 89, 0);
                }
                if n == 14 {
                    e.midi(0x89, 74, 0);
                }
            }
            a.render(&mut x, &mut y);
            b.render(&mut l, &mut r);
            assert_eq!(x.map(f32::to_bits), l.map(f32::to_bits));
            assert_eq!(y.map(f32::to_bits), r.map(f32::to_bits));
            assert_eq!(a.lfo_trace().read(1.), b.lfo_trace().read(1.));
            if n == 0 {
                let [mut late, tail] = delayed.pop().unwrap();
                let h = &mut a.overlap.as_mut().unwrap().pool[0];
                assert!(h.cancelled.load(Ordering::Relaxed));
                late.run(&AtomicBool::new(false));
                assert!(stale.push(late).is_ok());
                assert!(stale.push(tail).is_ok());
            }
            if n == 1 {
                let spare = delayed.pop().unwrap();
                let original = original.take().unwrap();
                let h = &mut a.overlap.as_mut().unwrap().pool[0];
                h.tx = original.0;
                h.rx = original.1;
                h.spare = spare.map(Some);
            }
        }
    }

    #[test]
    fn one_checkpoint_finishes_only_the_unreturned_tail() {
        let mut a = chord();
        let mut b = chord();
        let Some(helper) = a.overlap.as_mut().map(|h| &mut h.pool[0]) else {
            return;
        };
        let patch = LabPatch::from_params(b.params());
        let plan = QuadPlan::new(&patch).unwrap();
        let render = |v: &[Voice]| {
            Render::new(
                &patch,
                Some(plan),
                v,
                Member::default(),
                -0.1,
                0.3,
                1. / 192.,
                1. / 288.,
                0.67,
            )
        };
        let mut split = render(&a.voices);
        let mut direct = render(&b.voices);
        let (tx, mut delayed) = RingBuffer::new(1);
        let (mut return_to_main, rx) = RingBuffer::new(2);
        helper.tx = tx;
        helper.rx = rx;
        assert!(helper.submit(&split, Some(plan), &a.voices, &[10, 11], 256, Some(11)));
        let [mut head, _tail] = delayed.pop().unwrap();
        head.len = 192;
        head.run(&AtomicBool::new(false));
        assert!(return_to_main.push(head).is_ok());
        split.active &= !(3 << 10);
        let mut l = [0.; 256];
        let mut r = l;
        for i in 0..256 {
            (l[i], r[i]) = split.sample(&mut a.voices);
        }
        helper.mix(
            &mut split,
            &mut a.voices,
            &mut l,
            &mut r,
            Some(11),
            &mut a.probe,
        );
        assert!(helper.cancelled.load(Ordering::Relaxed));
        for i in 0..256 {
            let (x, y) = direct.sample(&mut b.voices);
            assert_eq!([l[i].to_bits(), r[i].to_bits()], [x.to_bits(), y.to_bits()]);
        }
        let mut after = render(&a.voices);
        for _ in 0..256 {
            assert_eq!(after.sample(&mut a.voices), direct.sample(&mut b.voices));
        }
    }
}
