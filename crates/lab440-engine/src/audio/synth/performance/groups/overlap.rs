//! Render independent pairs of notes alongside the main audio thread.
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

const LIMIT: usize = 256;
const NOTES: usize = 2;
const MAX_WORKERS: usize = 4;
type Frame = [(f32, f32); NOTES];
struct Job {
    start: usize,
    voices: Vec<Voice>,
    patch: LabPatch,
    plan: QuadPlan,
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
        let mut render = Render::new(
            &self.patch,
            Some(self.plan),
            &self.voices,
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
            for (j, pair) in self.voices.chunks_exact_mut(2).enumerate() {
                let [a, b] = pair else { continue };
                let xy = render.duo(&self.plan, a, b);
                render.mix(2 * j, a, xy[0], &mut row[2 * j]);
                render.mix(2 * j + 1, b, xy[1], &mut row[2 * j + 1]);
            }
            if let Some(k) = self.tap {
                self.trace[i] = self.voices[k].circuit.units[0].probe_lfo();
            }
        }
    }
}

// Only the state advanced by Render::duo returns to the audio thread.
fn history(to: &mut Voice, from: &Voice) {
    to.circuit.units[..2].copy_from_slice(&from.circuit.units[..2]);
    to.circuit.pan = from.circuit.pan;
    to.mpe_ramp = from.mpe_ramp;
    to.mpe_cents = from.mpe_cents;
}

fn snapshot(to: &mut Voice, v: &Voice) {
    history(to, v);
    to.circuit.levels = v.circuit.levels;
    to.channel = v.channel;
    to.note_id = v.note_id;
    to.active = true;
    to.stage = v.stage;
    to.velocity = v.velocity;
    to.env = v.env;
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
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        self.worker.unpark();
    }
}

impl Worker {
    fn new() -> Option<Self> {
        let (tx, mut incoming) = RingBuffer::<[Box<Job>; 2]>::new(1);
        let (mut done, rx) = RingBuffer::new(2);
        let stop = Arc::new(AtomicBool::new(false));
        let quit = stop.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancel = cancelled.clone();
        let spare = std::array::from_fn(|_| {
            Some(Box::new(Job {
                start: 0,
                voices: (0..NOTES).map(|_| Voice::new(1)).collect(),
                patch: LabPatch::default(),
                plan: QuadPlan::default(),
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
                while !quit.load(Ordering::Acquire) {
                    if let Ok([mut job, mut tail]) = incoming.pop() {
                        // Publish an intermediate state so that a slow core need
                        // not finish the entire slice to contribute useful work.
                        let len = job.len;
                        job.len = len * 3 / 4;
                        job.run(&cancel);
                        tail.start = job.len;
                        tail.len = len;
                        tail.patch = job.patch;
                        tail.plan = job.plan;
                        tail.controls = job.controls;
                        tail.manager = job.manager;
                        tail.tap = job.tap;
                        for (to, v) in tail.voices.iter_mut().zip(&job.voices) {
                            snapshot(to, v);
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
        })
    }

    fn submit(
        &mut self,
        render: &Render<'_>,
        plan: QuadPlan,
        voices: &[Voice],
        ids: [usize; NOTES],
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
        self.ids = ids;
        for (to, k) in job.voices.iter_mut().zip(ids) {
            let v = &voices[k];
            snapshot(to, v);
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
        let ids = self.ids;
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
                for (x, y) in job.out[i] {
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
            for (from, k) in job.voices.iter().zip(ids) {
                history(&mut voices[k], from);
            }
        }
        if completed < left.len().min(right.len()) {
            self.cancelled.store(true, Ordering::Relaxed);
            render.active = ids.iter().fold(0u32, |mask, &k| mask | (1 << k));
            for (l, r) in left.iter_mut().zip(right).skip(completed) {
                (*l, *r) = render.accumulate(voices, (*l, *r));
                if trailing
                    && let Some(i) = tap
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

    pub(in crate::audio::synth) fn new() -> Option<Self> {
        let cpus = thread::available_parallelism().ok()?.get();
        let n = (cpus / 2).saturating_sub(1).min(MAX_WORKERS);
        if n == 0 {
            return None;
        }
        let slot = WorkerSlot::claim(&POOLS)?;
        let pool: Vec<_> = (0..n).map_while(|_| Worker::new()).collect();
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
        if count < 6
            || !count.is_multiple_of(2)
            || render.patch.unison != 2
            || !(64..=LIMIT).contains(&len)
        {
            return false;
        }
        let Some(plan) = render.plan else {
            return false;
        };
        // A retiring note would change subsequent SIMD pairs. In that case
        // keep the original per-sample walk for the entire block.
        if voices.iter().filter(|v| v.active).any(|v| {
            v.stage == EnvStage::StealFade
                || v.env <= 0.
                || !ready(v, 2)
                || v.circuit.units[..2]
                    .iter()
                    .any(|u| !u.stable_block(v.stage == EnvStage::Release, render.patch, len))
        }) {
            return false;
        }
        // Keep at least two pairs on the audio thread while helpers work.
        let mut prefix = render.active;
        let mut started = 0;
        for worker in &mut self.pool {
            if prefix.count_ones() <= 4 {
                break;
            }
            let mut next = prefix;
            let mut ids = [0usize; NOTES];
            for id in ids.iter_mut().rev() {
                let index = 31 - next.leading_zeros();
                next &= !(1 << index);
                *id = index as usize;
            }
            if !worker.submit(render, plan, voices, ids, len, tap) {
                break;
            }
            prefix = next;
            started += 1;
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
                && let Some(x) = voices[i].circuit.units[0].probe_lfo()
            {
                probe.push(x);
            }
        }
        // Consume in note order, including fallback on an unavailable worker.
        for worker in self.pool[..started].iter_mut().rev() {
            worker.mix(render, voices, left, right, tap, probe);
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
        let mut p = lab::preset(0);
        p.set_param(lab::MPE, 1.);
        p.set_param(lab::UNISON, 1. / 3.);
        let mut graph = super::super::tests::wired();
        graph.disconnect(lab::graph::Node::Vco3, lab::graph::Input::Mix);
        lab::matrix::store_graph(&mut p.lab, graph);
        let mut engine = NativeSynthEngine::new(p, 48000);
        for i in 1..=12u8 {
            engine.midi(0x90 | i, 29 + 5 * i, 60 + 5 * i);
            engine.midi(0xe0 | i, 7 * i, 60 + i);
            engine.midi(0xb0 | i, 74, 8 * i);
            engine.midi(0xd0 | i, 10 * i, 0);
        }
        engine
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
        assert!(helper.submit(&split, plan, &a.voices, [10, 11], 256, Some(11)));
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
