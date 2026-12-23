//! Main thread sends a coalesced patch and edit mask. Only process/flush
//! may write the CLAP output event list, in host order at sample offset 0.
use super::{Instance, abi::*, params, state::Snapshot};
use lab440_engine::PARAMS;
#[cfg(target_os = "linux")]
use lab440_engine::State;
use std::{ffi::c_void, ptr};

#[repr(C)]
struct OutputEvents {
    ctx: *mut c_void,
    push: unsafe extern "C" fn(*const Self, *const Header) -> bool,
}

#[repr(C)]
struct Gesture {
    header: Header,
    id: u32,
}

impl Instance {
    #[cfg(target_os = "linux")]
    pub(super) fn edit(&self, after: State) {
        let mut pending = self.current.get();
        if pending.state == after {
            return;
        }
        for (p, dirty) in PARAMS.iter().zip(&mut pending.edits) {
            *dirty |= pending.state.get(p.id) != after.get(p.id);
        }
        pending.revision = pending.revision.wrapping_add(1);
        pending.state = after;
        self.current.set(pending);
        self.to_audio.send(pending);
        self.request_flush();
    }
    pub(super) fn request_flush(&self) {
        let host = unsafe { &*self.host };
        if let Some(ext) = host.get_extension {
            let ptr = unsafe { ext(host, c"clap.params".as_ptr()) }.cast::<HostParams>();
            if let Some(params) = unsafe { ptr.as_ref() }
                && let Some(request) = params.request_flush
            {
                unsafe { request(host) }
                return;
            }
        }
        if let Some(request) = host.request_process {
            unsafe { request(host) };
        }
    }
}

// The host's output list can fill up midway through a group of parameter
// edits. Keep at most one latest value per control, including the phase of
// a partially emitted gesture. This also bounds memory while the host sleeps.
#[derive(Clone, Copy)]
enum Phase {
    Idle,
    Begin,
    Value,
    End,
}

pub(super) struct Outgoing {
    stage: [Phase; PARAMS.len()],
    values: [f64; PARAMS.len()],
    active: bool,
}

impl Default for Outgoing {
    fn default() -> Self {
        Self {
            stage: [Phase::Idle; PARAMS.len()],
            values: [0.; PARAMS.len()],
            active: false,
        }
    }
}
impl Outgoing {
    pub(super) fn update(&mut self, snapshot: &Snapshot) {
        for (i, p) in PARAMS.iter().enumerate() {
            if snapshot.restore {
                // Cancel stale values while balancing accepted gesture starts.
                self.stage[i] = match self.stage[i] {
                    Phase::End | Phase::Value => Phase::End,
                    _ => Phase::Idle,
                };
            }
            if snapshot.edits[i] {
                self.values[i] = params::plain(p, snapshot.state.get(p.id));
                self.stage[i] = match self.stage[i] {
                    Phase::End | Phase::Value => Phase::Value,
                    _ => Phase::Begin,
                };
                self.active = true;
            }
        }
    }

    pub(super) fn drain(&mut self, events: *const c_void) -> bool {
        if !self.active {
            return true;
        }
        let Some(out) = (unsafe { events.cast::<OutputEvents>().as_ref() }) else {
            return false;
        };
        for (i, p) in PARAMS.iter().enumerate() {
            if matches!(self.stage[i], Phase::Idle) {
                continue;
            }
            let mut gesture = Gesture {
                header: Header {
                    size: size_of::<Gesture>() as u32,
                    kind: 7,
                    flags: 1,
                    ..Header::default()
                },
                id: p.id,
            };
            if matches!(self.stage[i], Phase::Begin) {
                if !unsafe { (out.push)(out, &gesture.header) } {
                    return false;
                }
                self.stage[i] = Phase::Value;
            }
            if matches!(self.stage[i], Phase::Value) {
                let value = Value {
                    header: Header {
                        size: size_of::<Value>() as u32,
                        kind: 5,
                        flags: 1,
                        ..Header::default()
                    },
                    param: p.id,
                    cookie: ptr::null_mut(),
                    note_id: -1,
                    port: -1,
                    channel: -1,
                    key: -1,
                    value: self.values[i],
                };
                if !unsafe { (out.push)(out, &value.header) } {
                    return false;
                }
                self.stage[i] = Phase::End;
            }
            gesture.header.kind = 8;
            if !unsafe { (out.push)(out, &gesture.header) } {
                return false;
            }
            self.stage[i] = Phase::Idle;
        }
        self.active = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Log {
        room: usize,
        kinds: Vec<u16>,
        values: Vec<f64>,
    }
    unsafe extern "C" fn push(out: *const OutputEvents, header: *const Header) -> bool {
        let log = unsafe { &mut *(*out).ctx.cast::<Log>() };
        if log.room == 0 {
            return false;
        }
        log.room -= 1;
        let kind = unsafe { (*header).kind };
        log.kinds.push(kind);
        if kind == 5 {
            log.values.push(unsafe { (*header.cast::<Value>()).value });
        }
        true
    }
    #[test]
    fn partial_output_resumes_gesture_and_coalesces_the_latest_edit() {
        let mut log = Log {
            room: 1,
            ..Default::default()
        };
        let out = OutputEvents {
            ctx: ptr::from_mut(&mut log).cast(),
            push,
        };
        let events = ptr::from_ref(&out).cast();
        let mut pending = Outgoing::default();
        let mut snapshot = Snapshot {
            state: Default::default(),
            restore: false,
            revision: 1,
            edits: [false; PARAMS.len()],
        };
        let i = PARAMS.iter().position(|p| p.id == 339).unwrap();
        snapshot.edits[i] = true;
        snapshot.state.set(339, 0.25);
        pending.update(&snapshot);
        assert!(!pending.drain(events));
        snapshot.state.set(339, 0.75);
        pending.update(&snapshot);
        log.room = 1;
        assert!(!pending.drain(events));
        log.room = 1;
        assert!(pending.drain(events));
        assert_eq!(log.kinds, [7, 5, 8]);
        assert_eq!(log.values, [0.75]);
    }
}
