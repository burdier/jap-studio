//! The UI stays on the main thread even with hosts lacking timer-support.
use super::{abi::Host, gui_abi::HostTimers};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

pub(super) enum Timer {
    Native {
        host: *const Host,
        timers: *const HostTimers,
        id: u32,
    },
    Wake {
        stop: Arc<AtomicBool>,
        worker: JoinHandle<()>,
    },
}

impl Timer {
    pub(super) fn start(host: &Host) -> Option<Self> {
        if let Some(ext) = host.get_extension {
            let timers = unsafe { ext(host, c"clap.timer-support".as_ptr()) }.cast::<HostTimers>();
            let mut id = u32::MAX;
            if !timers.is_null() && unsafe { ((*timers).register)(host, 16, &mut id) } {
                return Some(Self::Native { host, timers, id });
            }
        }
        // request_callback is thread-safe. No plugin pointers or GUI state
        // cross this boundary. Stop and join before the host can unload us.
        let wake = host.request_callback?;
        let host = host as *const Host as usize;
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let worker = thread::Builder::new()
            .name("Lab 440 UI wake".into())
            .spawn(move || {
                loop {
                    thread::park_timeout(Duration::from_millis(20));
                    if flag.load(Ordering::Acquire) {
                        break;
                    }
                    unsafe { wake(host as *const Host) };
                }
            })
            .ok()?;
        Some(Self::Wake { stop, worker })
    }
    pub(super) fn stop(self) {
        match self {
            Self::Native { host, timers, id } => {
                unsafe { ((*timers).unregister)(host, id) };
            }
            Self::Wake { stop, worker } => {
                stop.store(true, Ordering::Release);
                worker.thread().unpark();
                let _ = worker.join();
            }
        }
    }
}
