//! State is restored on the main thread even while process() is running.
//! Independent latest-value exchanges keep both directions bounded and lock-free.
use super::{Instance, abi::*};
use lab440_engine::{LEGACY_STATE_SIZE, PARAMS, STATE_SIZE, State};
use std::{
    cell::{Cell, UnsafeCell},
    sync::atomic::{AtomicUsize, Ordering},
};

#[derive(Clone, Copy)]
pub(super) struct Snapshot {
    pub revision: u64,
    pub state: State,
    pub restore: bool,
    pub edits: [bool; PARAMS.len()],
}

pub(super) struct Exchange {
    slots: [UnsafeCell<Snapshot>; 3],
    writer: Cell<usize>,
    reader: Cell<usize>,
    middle: AtomicUsize,
}

const READY: usize = 4;
impl Exchange {
    pub(super) fn new(value: Snapshot) -> Self {
        Self {
            slots: std::array::from_fn(|_| UnsafeCell::new(value)),
            writer: Cell::new(0),
            reader: Cell::new(1),
            middle: AtomicUsize::new(2),
        }
    }
    // Exactly one writer and one reader per exchange. They each own one
    // private slot. A swap transfers ownership through the third (middle) slot.
    pub(super) fn send(&self, value: Snapshot) {
        let slot = self.writer.get();
        unsafe { *self.slots[slot].get() = value };
        self.writer
            .set(self.middle.swap(slot | READY, Ordering::AcqRel) & !READY);
    }
    pub(super) fn receive(&self) -> Option<Snapshot> {
        if self.middle.load(Ordering::Acquire) & READY == 0 {
            return None;
        }
        let slot = self.middle.swap(self.reader.get(), Ordering::AcqRel) & !READY;
        self.reader.set(slot);
        Some(unsafe { *self.slots[slot].get() })
    }
}
impl Instance {
    pub(super) fn main_state(&self) -> State {
        // An in-flight audio block may still publish the old preset after load().
        if let Some(snapshot) = self.to_main.receive()
            && snapshot.revision == self.current.get().revision
        {
            self.current.set(snapshot);
        }
        self.current.get().state
    }

    pub(super) fn rescan_values(&self) {
        let host = unsafe { &*self.host };
        let Some(ext) = host.get_extension else {
            return;
        };
        let ptr = unsafe { ext(host, c"clap.params".as_ptr()) }.cast::<HostParams>();
        if let Some(params) = unsafe { ptr.as_ref() }
            && let Some(rescan) = params.rescan
        {
            unsafe { rescan(host, 1) }; // CLAP_PARAM_RESCAN_VALUES
        }
    }
}

pub(super) static STATE_EXT: StateExt = StateExt { save, load };

unsafe extern "C" fn save(plugin: &Plugin, stream: *const OutputStream) -> bool {
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return false;
    };
    let bytes = plugin.instance().main_state().encode();
    let mut remaining = bytes.as_slice();
    while !remaining.is_empty() {
        let n =
            unsafe { (stream.write)(stream, remaining.as_ptr().cast(), remaining.len() as u64) };
        if n <= 0 || n as u64 > remaining.len() as u64 {
            return false;
        }
        remaining = &remaining[n as usize..];
    }
    true
}
unsafe extern "C" fn load(plugin: &Plugin, stream: *const InputStream) -> bool {
    let Some(stream) = (unsafe { stream.as_ref() }) else {
        return false;
    };
    let mut bytes = [0u8; STATE_SIZE];
    // Read just the signature before choosing the payload size. Some hosts
    // concatenate chunks, so never probe beyond an older version's end.
    let read = |mut remaining: &mut [u8]| {
        while !remaining.is_empty() {
            let n = unsafe {
                (stream.read)(
                    stream,
                    remaining.as_mut_ptr().cast(),
                    remaining.len() as u64,
                )
            };
            if n <= 0 || n as u64 > remaining.len() as u64 {
                return false;
            }
            remaining = &mut remaining[n as usize..];
        }
        true
    };
    if !read(&mut bytes[..6]) {
        return false;
    }
    let len = if &bytes[..6] == b"L440\x01\x00" {
        LEGACY_STATE_SIZE
    } else {
        STATE_SIZE
    };
    if !read(&mut bytes[6..len]) {
        return false;
    }
    let Some(state) = State::decode(&bytes[..len]) else {
        return false;
    };
    let instance = plugin.instance();
    let revision = instance.current.get().revision.wrapping_add(1);
    let snapshot = Snapshot {
        revision,
        state,
        restore: true,
        edits: [false; PARAMS.len()],
    };
    instance.current.set(snapshot);
    instance.to_audio.send(snapshot);
    instance.rescan_values();
    true
}
