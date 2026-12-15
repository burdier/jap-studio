//! Standard editor → processor contract; does not define plugin-specific controls or mappings.
#![allow(non_snake_case)]
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering},
};
use vst3::{
    Class,
    Steinberg::{Vst::*, *},
};
pub(crate) type Edit = (u64, ParamID, f64);
static GLOBAL_TOUCH_SEQ: AtomicU64 = AtomicU64::new(1);
pub(super) struct EditQueue {
    sender: rtrb::Producer<Edit>,
    sequence: u64,
    latest: std::collections::BTreeMap<ParamID, (u64, f64)>,
    last_touched: Option<(u64, ParamID, f64)>,
}
impl Handler {
    pub(crate) fn new(sender: rtrb::Producer<Edit>) -> Self {
        Self {
            edits: Mutex::new(EditQueue {
                sender,
                sequence: 0,
                latest: Default::default(),
                last_touched: None,
            }),
            restart: AtomicI32::new(0),
            dirty: AtomicU64::new(0),
            resync_overflow: AtomicBool::new(false),
            applied: Default::default(),
        }
    }
    pub(super) fn revision(&self) -> u64 {
        self.edits.lock().map_or(0, |q| q.sequence)
    }
    pub(super) fn dirty_seq(&self) -> u64 {
        self.dirty.load(Ordering::Acquire)
    }
    pub(super) fn take_resync_overflow(&self) -> bool {
        self.resync_overflow.swap(false, Ordering::AcqRel)
    }
    pub(super) fn mark_resync_overflow(&self) {
        self.resync_overflow.store(true, Ordering::Release);
    }
    pub(super) fn has_edit_space(&self, needed: usize) -> bool {
        self.edits
            .lock()
            .is_ok_and(|queue| queue.sender.slots() >= needed)
    }
    pub(super) fn last_touched(&self) -> Option<(u64, ParamID, f64)> {
        self.edits.lock().ok().and_then(|q| q.last_touched)
    }
    /// Sends a host-originated change (MIDI Learn, automation, or resync) to the RT processor
    /// without overwriting the last parameter manually touched in the plugin window.
    pub(super) fn push_host_edit(&self, id: ParamID, value: f64) -> bool {
        if !value.is_finite() {
            return false;
        }
        let ok = self.edits.lock().is_ok_and(|mut queue| {
            let seq = queue.sequence + 1;
            let value = value.clamp(0., 1.);
            if queue.sender.push((seq, id, value)).is_err() {
                return false;
            }
            queue.sequence = seq;
            queue.latest.insert(id, (seq, value));
            true
        });
        if !ok {
            self.resync_overflow.store(true, Ordering::Release);
        }
        ok
    }
    pub(super) fn pending(&self, applied: u64) -> Result<Vec<(ParamID, f64)>, String> {
        let queue = self.edits.lock().map_err(|e| e.to_string())?;
        let mut edits: Vec<_> = queue
            .latest
            .iter()
            .filter(|(_, (seq, _))| *seq > applied)
            .map(|(&id, &(seq, value))| (seq, id, value))
            .collect();
        edits.sort_unstable_by_key(|e| e.0);
        Ok(edits
            .into_iter()
            .map(|(_, id, value)| (id, value))
            .collect())
    }
}
pub(crate) struct Handler {
    edits: Mutex<EditQueue>,
    pub applied: std::sync::Arc<std::sync::atomic::AtomicU64>,
    pub restart: AtomicI32,
    dirty: AtomicU64,
    resync_overflow: AtomicBool,
}
impl Class for Handler {
    type Interfaces = (IComponentHandler, IComponentHandler2);
}
impl IComponentHandlerTrait for Handler {
    unsafe fn beginEdit(&self, _: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn performEdit(&self, id: ParamID, value: f64) -> tresult {
        if !value.is_finite() {
            return kInvalidArgument;
        }
        if self.edits.lock().is_ok_and(|mut queue| {
            let seq = queue.sequence + 1;
            let value = value.clamp(0., 1.);
            if queue.sender.push((seq, id, value)).is_err() {
                return false;
            }
            queue.sequence = seq;
            queue.latest.insert(id, (seq, value));
            let touch_seq = GLOBAL_TOUCH_SEQ.fetch_add(1, Ordering::Relaxed);
            queue.last_touched = Some((touch_seq, id, value));
            true
        }) {
            kResultOk
        } else {
            self.resync_overflow.store(true, Ordering::Release);
            kResultFalse
        }
    }
    unsafe fn endEdit(&self, _: ParamID) -> tresult {
        kResultOk
    }
    unsafe fn restartComponent(&self, flags: i32) -> tresult {
        self.restart.fetch_or(flags, Ordering::Relaxed);
        kResultOk
    }
}
impl IComponentHandler2Trait for Handler {
    unsafe fn setDirty(&self, state: TBool) -> tresult {
        if state != 0 {
            self.dirty.fetch_add(1, Ordering::Release);
        }
        kResultOk
    }
    unsafe fn requestOpenEditor(&self, _: FIDString) -> tresult {
        kNotImplemented
    }
    unsafe fn startGroupEdit(&self) -> tresult {
        kResultOk
    }
    unsafe fn finishGroupEdit(&self) -> tresult {
        self.dirty.fetch_add(1, Ordering::Release);
        kResultOk
    }
}
