//! The component and host may exchange state while audio is running. The audio
//! thread only tries once and can defer publishing until the next block.
use super::*;
use lab440_engine::{LEGACY_STATE_SIZE, STATE_SIZE, State};
use std::{
    cell::UnsafeCell,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
struct Snapshot {
    value: State,
    restore: bool,
}

#[derive(Default)]
pub(crate) struct Mailbox {
    busy: AtomicBool,
    snapshot: UnsafeCell<Snapshot>,
}

impl Mailbox {
    fn access<T>(&self, apply: impl FnOnce(&mut Snapshot) -> T) -> Option<T> {
        if self
            .busy
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return None;
        }
        // SAFETY: exactly one caller owns the slot. Only copies happen here,
        // never host callbacks, stream I/O or engine work.
        let result = apply(unsafe { &mut *self.snapshot.get() });
        self.busy.store(false, Ordering::Release);
        Some(result)
    }

    pub fn consume(&self) -> Option<State> {
        self.access(|s| std::mem::take(&mut s.restore).then_some(s.value))
            .flatten()
    }

    pub fn publish(&self, value: State) -> bool {
        self.access(|s| {
            if !s.restore {
                s.value = value;
            }
        })
        .is_some()
    }

    pub fn recall(&self, value: State) -> tresult {
        self.control(|s| {
            s.value = value;
            s.restore = true;
        })
        .map_or(kResultFalse, |_| kResultOk)
    }

    pub fn current(&self) -> Option<State> {
        self.control(|s| s.value)
    }

    fn control<T>(&self, mut apply: impl FnMut(&mut Snapshot) -> T) -> Option<T> {
        for _ in 0..256 {
            if let Some(result) = self.access(&mut apply) {
                return Some(result);
            }
            std::thread::yield_now();
        }
        None
    }
}

pub(crate) unsafe fn read_state(stream: *mut IBStream) -> Option<State> {
    let stream = unsafe { ComRef::from_raw(stream) }?;
    let mut bytes = [0u8; STATE_SIZE];
    let read = |mut cursor: &mut [u8]| {
        while !cursor.is_empty() {
            let mut done = 0;
            let code =
                unsafe { stream.read(cursor.as_mut_ptr().cast(), cursor.len() as i32, &mut done) };
            if code != kResultOk || done <= 0 || done as usize > cursor.len() {
                return None;
            }
            cursor = &mut cursor[done as usize..];
        }
        Some(())
    };
    read(&mut bytes[..6])?;
    let len = if &bytes[..6] == b"L440\x01\x00" {
        LEGACY_STATE_SIZE
    } else {
        STATE_SIZE
    };
    read(&mut bytes[6..len])?;
    State::decode(&bytes[..len])
}

pub(crate) unsafe fn write_state(stream: *mut IBStream, state: State) -> tresult {
    let Some(stream) = (unsafe { ComRef::from_raw(stream) }) else {
        return kInvalidArgument;
    };
    let mut bytes = state.encode();
    let mut cursor = &mut bytes[..];
    while !cursor.is_empty() {
        let mut done = 0;
        let code =
            unsafe { stream.write(cursor.as_mut_ptr().cast(), cursor.len() as i32, &mut done) };
        if code != kResultOk || done <= 0 || done as usize > cursor.len() {
            return kResultFalse;
        }
        cursor = &mut cursor[done as usize..];
    }
    kResultOk
}
