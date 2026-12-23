//! Ask the desktop's RealtimeKit service for negative nice, not SCHED_FIFO.
//! No process-wide rlimits or policy changes. A missing bus or denial leaves
//! normal scheduling in place, including in containers without a system bus.
use crate::audio::dynlib::DynLib;
use std::{
    ffi::{c_char, c_int, c_void},
    sync::{
        Arc, OnceLock, Weak,
        atomic::{AtomicI32, Ordering},
        mpsc::{self, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

const STREAM_NICE: i32 = -10;
const WORKER_NICE: i32 = -6;
const QUEUE: usize = 64;

struct Request {
    tid: Weak<AtomicI32>,
    nice: i32,
    deadline: Instant,
}

pub(in crate::audio) struct Priority {
    tid: Option<Arc<AtomicI32>>,
    pending: bool,
}

impl Priority {
    pub fn stream() -> Self {
        Self::prepare(STREAM_NICE)
    }

    pub fn worker() -> Self {
        Self::prepare(WORKER_NICE)
    }

    // Called while building the stream/pool, never on its callback.
    fn prepare(nice: i32) -> Self {
        static BROKER: OnceLock<Option<SyncSender<Request>>> = OnceLock::new();
        let mut ticket = Self {
            tid: None,
            pending: false,
        };
        if cfg!(test) {
            return ticket;
        }
        if let Some(tx) = BROKER.get_or_init(broker) {
            let tid = Arc::new(AtomicI32::new(0));
            if tx
                .try_send(Request {
                    tid: Arc::downgrade(&tid),
                    nice,
                    deadline: Instant::now() + Duration::from_secs(5),
                })
                .is_ok()
            {
                ticket.tid = Some(tid);
                ticket.pending = true;
            }
        }
        ticket
    }

    // CPAL owns the thread. Only publish its ID once, with no I/O, allocation,
    // locking, notification, D-Bus or scheduling calls in the render path.
    #[inline]
    pub fn entered(&mut self) {
        if self.pending {
            if let Some(tid) = &self.tid {
                // SAFETY: gettid takes no arguments and returns the calling Linux TID.
                tid.store(unsafe { libc::gettid() }, Ordering::Release);
            }
            self.pending = false;
        }
    }
}

fn broker() -> Option<SyncSender<Request>> {
    let (tx, rx) = mpsc::sync_channel::<Request>(QUEUE);
    thread::Builder::new()
        .name("jap-priority".into())
        .spawn(move || {
            let mut pending = Vec::with_capacity(QUEUE);
            while let Ok(first) = rx.recv() {
                pending.push(first);
                // Batch starts, but never wait for one stream before serving another.
                let mut bus = None;
                while !pending.is_empty() {
                    pending.extend(rx.try_iter().take(QUEUE - pending.len()));
                    pending.retain(|req| {
                        let Some(id) = req.tid.upgrade() else {
                            return false;
                        };
                        if Instant::now() >= req.deadline {
                            return false;
                        }
                        let tid = id.load(Ordering::Acquire);
                        if tid <= 0 {
                            return true;
                        }
                        // Only a live, ordinary thread from this process is eligible.
                        // RTKit also verifies that the caller owns the target.
                        if eligible(tid, req.nice) {
                            if let Some(client) = bus.get_or_insert_with(|| RtKit::connect().ok()) {
                                client.request(tid, req.nice);
                            }
                        }
                        false
                    });
                    if !pending.is_empty() {
                        thread::sleep(Duration::from_millis(8));
                    }
                }
            }
        })
        .ok()?;
    Some(tx)
}

fn eligible(tid: i32, target: i32) -> bool {
    // SAFETY: query-only Linux APIs; neither takes pointers. Never lower an
    // existing grant or touch a thread using a real-time scheduling policy.
    unsafe {
        std::path::Path::new(&format!("/proc/self/task/{tid}")).exists()
            && libc::sched_getscheduler(tid) == libc::SCHED_OTHER
            && libc::getpriority(libc::PRIO_PROCESS, tid as u32) > target
    }
}

type Bus = *mut c_void;
type Open = unsafe extern "C" fn(*mut Bus) -> c_int;
type Close = unsafe extern "C" fn(Bus) -> Bus;
type Timeout = unsafe extern "C" fn(Bus, u64) -> c_int;
type Call = unsafe extern "C" fn(
    Bus,
    *const c_char,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_void,
    *mut *mut c_void,
    *const c_char,
    ...
) -> c_int;

struct RtKit {
    _lib: DynLib,
    bus: Bus,
    close: Close,
    call: Call,
}

impl RtKit {
    fn connect() -> Result<Self, String> {
        let lib = DynLib::open(c"libsystemd.so.0")?;
        // SAFETY: signatures follow sd-bus.h. Load all symbols before opening.
        // The connection is used and closed exclusively on this helper thread.
        unsafe {
            let open: Open = lib.symbol(c"sd_bus_open_system")?;
            let close: Close = lib.symbol(c"sd_bus_flush_close_unref")?;
            let timeout: Timeout = lib.symbol(c"sd_bus_set_method_call_timeout")?;
            let call: Call = lib.symbol(c"sd_bus_call_method")?;
            let mut bus = std::ptr::null_mut();
            if open(&mut bus) < 0 {
                return Err("No system bus".into());
            }
            let client = Self {
                _lib: lib,
                bus,
                close,
                call,
            };
            if timeout(bus, 300_000) < 0 {
                return Err("No bounded call timeout".into());
            }
            Ok(client)
        }
    }
    fn request(&self, tid: i32, nice: i32) {
        let name = c"org.freedesktop.RealtimeKit1";
        // SAFETY: "ti" is the RTKit signature (uint64 thread, int32 nice).
        // No reply body is required. Failure is deliberately non-fatal.
        unsafe {
            (self.call)(
                self.bus,
                name.as_ptr(),
                c"/org/freedesktop/RealtimeKit1".as_ptr(),
                name.as_ptr(),
                c"MakeThreadHighPriority".as_ptr(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                c"ti".as_ptr(),
                tid as u64,
                nice,
            );
        }
    }
}

impl Drop for RtKit {
    fn drop(&mut self) {
        // SAFETY: unique connection, released before unloading libsystemd.
        unsafe {
            (self.close)(self.bus);
        }
    }
}
