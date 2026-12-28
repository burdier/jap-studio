//! Parameter changes at zero offset per musical segment; no RT allocations.
#![allow(non_snake_case)]
use std::{cell::Cell, ptr};
use vst3::{
    Class, ComPtr, ComWrapper,
    Steinberg::{Vst::*, *},
};
pub(super) struct Point {
    id: Cell<ParamID>,
    value: Cell<f64>,
    ready: Cell<bool>,
}
impl Class for Point {
    type Interfaces = (IParamValueQueue,);
}
impl IParamValueQueueTrait for Point {
    unsafe fn getParameterId(&self) -> ParamID {
        self.id.get()
    }
    unsafe fn getPointCount(&self) -> i32 {
        i32::from(self.ready.get())
    }
    unsafe fn getPoint(&self, index: i32, offset: *mut i32, value: *mut f64) -> tresult {
        if !self.ready.get() || index != 0 || offset.is_null() || value.is_null() {
            return kInvalidArgument;
        }
        unsafe {
            *offset = 0;
            *value = self.value.get();
        }
        kResultOk
    }
    unsafe fn addPoint(&self, _: i32, value: f64, index: *mut i32) -> tresult {
        if !value.is_finite() {
            return kInvalidArgument;
        }
        if !index.is_null() {
            unsafe {
                *index = 0;
            }
        }
        self.value.set(value.clamp(0., 1.));
        self.ready.set(true);
        kResultOk
    }
}
pub(super) struct Changes {
    points: Vec<(ComWrapper<Point>, ComPtr<IParamValueQueue>)>,
    count: Cell<usize>,
}
impl Changes {
    pub fn new(capacity: usize) -> Self {
        Self {
            points: (0..capacity)
                .map(|_| {
                    let point = ComWrapper::new(Point {
                        id: Cell::new(0),
                        value: Cell::new(0.),
                        ready: Cell::new(false),
                    });
                    let interface = point.to_com_ptr().unwrap();
                    (point, interface)
                })
                .collect(),
            count: Cell::new(0),
        }
    }
    pub fn send_latest(&self, queue: &mut rtrb::Producer<(u32, f64)>) {
        for (point, _) in &self.points[..self.count.get()] {
            if point.ready.get() {
                let _ = queue.push((point.id.get(), point.value.get()));
            }
        }
    }
    pub fn clear(&self) {
        self.count.set(0);
    }
    pub fn set(&self, id: ParamID, value: f64) {
        if !value.is_finite() {
            return;
        }
        let mut index = 0;
        let queue = unsafe { self.addParameterData(&id, &mut index) };
        if !queue.is_null() {
            self.points[index as usize].0.value.set(value.clamp(0., 1.));
            self.points[index as usize].0.ready.set(true);
        }
    }
}
impl Class for Changes {
    type Interfaces = (IParameterChanges,);
}
impl IParameterChangesTrait for Changes {
    unsafe fn getParameterCount(&self) -> i32 {
        self.count.get() as i32
    }
    unsafe fn getParameterData(&self, index: i32) -> *mut IParamValueQueue {
        if index < 0 || index as usize >= self.count.get() {
            return ptr::null_mut();
        }
        self.points[index as usize].1.as_ptr()
    }
    unsafe fn addParameterData(
        &self,
        id: *const ParamID,
        index: *mut i32,
    ) -> *mut IParamValueQueue {
        if id.is_null() || index.is_null() {
            return ptr::null_mut();
        }
        let id = unsafe { *id };
        let found = self.points[..self.count.get()]
            .iter()
            .position(|(point, _)| point.id.get() == id);
        let slot = found.unwrap_or(self.count.get());
        if slot >= self.points.len() {
            return ptr::null_mut();
        }
        if found.is_none() {
            self.count.set(slot + 1);
            self.points[slot].0.id.set(id);
            self.points[slot].0.ready.set(false);
        }
        unsafe {
            *index = slot as i32;
        }
        self.points[slot].1.as_ptr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_retains_over_a_thousand_distinct_parameters_in_one_slice() {
        let changes = Changes::new(4096);
        for id in 0..1024u32 {
            changes.set(id, f64::from(id) / 1024.0);
        }
        unsafe {
            assert_eq!(changes.getParameterCount(), 1024);
            assert!(!changes.getParameterData(1023).is_null());
            assert_eq!(changes.points[1023].0.id.get(), 1023);
            assert!((changes.points[1023].0.value.get() - 1023.0 / 1024.0).abs() < 1e-9);
        }
    }

    #[test]
    fn queue_reuse_does_not_send_stale_or_invalid_values() {
        let changes = Changes::new(1);
        let (mut tx, mut rx) = rtrb::RingBuffer::new(8);
        changes.set(10, 0.25);
        changes.set(10, f64::NAN);
        changes.send_latest(&mut tx);
        assert_eq!(rx.pop().unwrap(), (10, 0.25));
        changes.clear();
        let mut i = 0;
        unsafe {
            changes.addParameterData(&42, &mut i);
            let point = &changes.points[0].0;
            assert_eq!(point.getPointCount(), 0);
            assert_eq!(point.addPoint(0, f64::INFINITY, &mut i), kInvalidArgument);
            changes.send_latest(&mut tx);
            assert!(rx.pop().is_err());
            assert_eq!(point.addPoint(0, 1.8, &mut i), kResultOk);
            changes.send_latest(&mut tx);
            assert_eq!(rx.pop().unwrap(), (42, 1.0));
        }
    }
}
