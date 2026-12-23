//! Dedicated DSP workers prepared off the audio thread. The callback can finish
//! a block without waiting for workers that never started running it.
use std::{
    hint,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicPtr, AtomicU8, AtomicUsize, Ordering},
    },
    thread::{self, JoinHandle},
};

const MAX_WORKERS: usize = 6;
const WORKER_SPIN_ITERS: usize = 64;

struct JobSlot {
    trampoline: fn(*const (), usize),
    data: *const (),
    count: usize,
    next: AtomicUsize,
}

impl JobSlot {
    fn run_tasks(&self) {
        loop {
            let idx = self.next.fetch_add(1, Ordering::Relaxed);
            if idx >= self.count {
                break;
            }
            (self.trampoline)(self.data, idx);
        }
    }
}

const IDLE: u8 = 0;
const OFFERED: u8 = 1;
const RUNNING: u8 = 2;

#[repr(align(64))]
struct WorkerGate(AtomicU8);

impl WorkerGate {
    fn claim(&self) -> Option<Claim<'_>> {
        self.0
            .compare_exchange(OFFERED, RUNNING, Ordering::Acquire, Ordering::Relaxed)
            .ok()
            .map(|_| Claim(&self.0))
    }

    fn revoke(&self) {
        if self.0.load(Ordering::Relaxed) == OFFERED {
            let _ = self
                .0
                .compare_exchange(OFFERED, IDLE, Ordering::Relaxed, Ordering::Relaxed);
        }
    }
}

struct Claim<'a>(&'a AtomicU8);
impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.0.store(IDLE, Ordering::Release);
    }
}

struct PoolShared {
    job: AtomicPtr<JobSlot>,
    shutdown: AtomicBool,
    gates: Vec<WorkerGate>,
}

/// Also closes admission on unwind, before the borrowed closure goes out of scope.
struct Published<'a> {
    shared: &'a PoolShared,
    wake: usize,
}

impl Drop for Published<'_> {
    fn drop(&mut self) {
        let gates = &self.shared.gates[..self.wake];
        // Close all pending offers first. A late wake may claim a *new* offer
        // only after its publisher has stored the corresponding JobSlot.
        for gate in gates {
            gate.revoke();
        }
        for gate in gates {
            // A claimed worker can be using a track bus or the stack slot.
            // Always wait for its release before mixing or reusing either.
            while gate.0.load(Ordering::Acquire) != IDLE {
                hint::spin_loop();
            }
        }
        self.shared
            .job
            .store(std::ptr::null_mut(), Ordering::Release);
    }
}

pub(super) struct AudioPool {
    shared: Arc<PoolShared>,
    workers: Vec<JoinHandle<()>>,
}

impl AudioPool {
    pub fn new(track_count: usize, live: bool) -> Option<Self> {
        if track_count < 2 {
            return None;
        }
        let cores = thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        let worker_count = cores
            .saturating_sub(1)
            .min(track_count - 1)
            .min(MAX_WORKERS);
        if worker_count == 0 {
            return None;
        }
        Self::start(worker_count, |shared, index| {
            let mut priority = live.then(crate::audio::priority::Priority::worker);
            thread::Builder::new()
                .name(format!("hay-audio-worker-{index}"))
                .spawn(move || {
                    if let Some(ticket) = &mut priority {
                        ticket.entered();
                    }
                    worker_loop(&shared, index);
                })
        })
    }

    fn start(
        worker_count: usize,
        mut spawn: impl FnMut(Arc<PoolShared>, usize) -> std::io::Result<JoinHandle<()>>,
    ) -> Option<Self> {
        let gates = (0..worker_count)
            .map(|_| WorkerGate(AtomicU8::new(IDLE)))
            .collect();
        let mut pool = Self {
            shared: Arc::new(PoolShared {
                job: AtomicPtr::new(std::ptr::null_mut()),
                shutdown: AtomicBool::new(false),
                gates,
            }),
            workers: Vec::with_capacity(worker_count),
        };
        // A failed spawn drops the partially built pool and joins its workers.
        for index in 0..worker_count {
            let handle = spawn(pool.shared.clone(), index).ok()?;
            pool.workers.push(handle);
        }
        Some(pool)
    }

    /// Process each index exactly once, with the calling thread sharing the work.
    pub fn execute<F>(&self, count: usize, f: F)
    where
        F: Fn(usize) + Sync,
    {
        if count <= 1 {
            if count == 1 {
                f(0);
            }
            return;
        }
        fn trampoline<F: Fn(usize) + Sync>(data: *const (), idx: usize) {
            // SAFETY: Published keeps the shared borrow valid until all claims exit.
            let f = unsafe { &*(data as *const F) };
            f(idx);
        }
        let slot = JobSlot {
            trampoline: trampoline::<F>,
            data: (&f as *const F).cast(),
            count,
            next: AtomicUsize::new(0),
        };
        // Only one caller may publish a stack pointer at a time. A nested
        // or concurrent call can process its own independent batch inline.
        if self
            .shared
            .job
            .compare_exchange(
                std::ptr::null_mut(),
                std::ptr::from_ref(&slot).cast_mut(),
                Ordering::AcqRel,
                Ordering::Relaxed,
            )
            .is_err()
        {
            slot.run_tasks();
            return;
        }
        let wake = self.workers.len().min(count - 1);
        let _published = Published {
            shared: &self.shared,
            wake,
        };
        for i in 0..wake {
            self.shared.gates[i].0.store(OFFERED, Ordering::Release);
            self.workers[i].thread().unpark();
        }
        slot.run_tasks();
    }
}

impl Drop for AudioPool {
    fn drop(&mut self) {
        self.shared.shutdown.store(true, Ordering::Release);
        for worker in &self.workers {
            worker.thread().unpark();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn worker_loop(shared: &PoolShared, index: usize) {
    let gate = &shared.gates[index];
    loop {
        for _ in 0..WORKER_SPIN_ITERS {
            if gate.0.load(Ordering::Relaxed) == OFFERED {
                break;
            }
            hint::spin_loop();
        }
        if shared.shutdown.load(Ordering::Acquire) {
            break;
        }
        if let Some(_claim) = gate.claim() {
            // SAFETY: acquire the offer *before* loading the job. The publisher
            // cannot retire the slot until this claim is dropped.
            let slot = unsafe { &*shared.job.load(Ordering::Relaxed) };
            slot.run_tasks();
        } else {
            thread::park();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn unscheduled_worker_never_holds_up_or_replays_a_finished_batch() {
        // Stand in for a worker that stays off CPU until both offers have expired.
        let pool = AudioPool::start(1, |_, _| Ok(thread::spawn(|| {}))).unwrap();
        let hits = AtomicUsize::new(0);
        for n in [3, 7] {
            pool.execute(n, |_| {
                hits.fetch_add(1, Ordering::Relaxed);
            });
            assert!(pool.shared.gates[0].claim().is_none());
            assert!(pool.shared.job.load(Ordering::Acquire).is_null());
        }
        assert_eq!(hits.into_inner(), 10);
    }

    #[test]
    fn an_acquired_job_must_finish_even_after_the_last_index_was_taken() {
        let gate = WorkerGate(AtomicU8::new(OFFERED));
        let claim = gate.claim().unwrap();
        gate.revoke();
        assert_eq!(gate.0.load(Ordering::Acquire), RUNNING);
        drop(claim);
        assert_eq!(gate.0.load(Ordering::Acquire), IDLE);
    }

    #[test]
    fn partial_start_joins_workers_before_falling_back_to_serial() {
        let stopped = Arc::new(AtomicBool::new(false));
        let result = AudioPool::start(2, |shared, index| {
            if index == 1 {
                return Err(std::io::Error::other("worker limit"));
            }
            let stopped = stopped.clone();
            Ok(thread::spawn(move || {
                worker_loop(&shared, index);
                stopped.store(true, Ordering::Release);
            }))
        });
        assert!(result.is_none());
        assert!(stopped.load(Ordering::Acquire));
    }

    #[test]
    fn audio_pool_executes_all_tasks_across_multiple_epochs() {
        let Some(pool) = AudioPool::new(8, false) else {
            return;
        };
        for epoch in 0..1000 {
            let count = (epoch % 16) + 1;
            let hits: Vec<AtomicUsize> = (0..count).map(|_| AtomicUsize::new(0)).collect();
            pool.execute(count, |idx| {
                hits[idx].fetch_add(1, Ordering::Relaxed);
            });
            for (idx, h) in hits.iter().enumerate() {
                assert_eq!(h.load(Ordering::Relaxed), 1, "epoch {epoch} idx {idx}");
            }
        }
    }
}
