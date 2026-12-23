//! Disjoint IDs for two editors allocating from identical restored counters.
//! Only the editing thread enters a lane. Existing IDs never change.
use std::cell::Cell;
thread_local! { static LANE: Cell<Option<bool>> = const { Cell::new(None) }; }

pub struct EditLane {
    previous: Option<bool>,
    _local: std::marker::PhantomData<std::rc::Rc<()>>,
}
impl EditLane {
    pub fn enter(host: bool) -> Self {
        Self {
            previous: LANE.replace(Some(host)),
            _local: std::marker::PhantomData,
        }
    }
}
impl Drop for EditLane {
    fn drop(&mut self) {
        LANE.set(self.previous);
    }
}
pub(super) fn accepts(id: u64) -> bool {
    LANE.get().is_none_or(|odd| (id & 1 == 1) == odd)
}
pub(super) fn next(id: u64) -> Option<u64> {
    id.checked_add(u64::from(!accepts(id)))
}
