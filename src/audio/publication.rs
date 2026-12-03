//! Small RCU: bounded lock-free readers; publishing and reclamation only on the writer.
use std::sync::{
    Mutex,
    atomic::{AtomicPtr, AtomicUsize, Ordering::SeqCst},
};
pub(crate) struct Publication<T> {
    current: AtomicPtr<T>,
    readers: AtomicUsize,
    retired: Mutex<Vec<Box<T>>>,
}
// All content accesses are shared; publishing is serialized by `retired`.
unsafe impl<T: Send + Sync> Send for Publication<T> {}
unsafe impl<T: Send + Sync> Sync for Publication<T> {}
impl<T> Publication<T> {
    pub fn new(value: T) -> Self {
        Self {
            current: AtomicPtr::new(Box::into_raw(Box::new(value))),
            readers: AtomicUsize::new(0),
            retired: Mutex::new(Vec::new()),
        }
    }
    pub fn read<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.readers.fetch_add(1, SeqCst);
        struct Guard<'a>(&'a AtomicUsize);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.fetch_sub(1, SeqCst);
            }
        }
        let _guard = Guard(&self.readers);
        // SeqCst: a reader of the previous pointer is visible before the writer
        // checks `readers`; a later reader only observes the new pointer.
        f(unsafe { &*self.current.load(SeqCst) })
    }
    pub fn publish(&self, value: T) {
        let mut retired = self.retired.lock().unwrap();
        let previous = self.current.swap(Box::into_raw(Box::new(value)), SeqCst);
        retired.push(unsafe { Box::from_raw(previous) });
        if self.readers.load(SeqCst) == 0 {
            retired.clear();
        }
    }
}
impl<T> Drop for Publication<T> {
    fn drop(&mut self) {
        drop(unsafe { Box::from_raw(*self.current.get_mut()) });
    }
}
