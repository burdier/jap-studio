//! LV2 core ABI for the same compressor as the rack. No UI, host services or workers required.
use elevate::{
    Primitive, ProcessSpec,
    primitives::compressor::{Compressor, Path},
};
use std::{
    ffi::{c_char, c_void},
    ptr,
};

type Handle = *mut c_void;

#[repr(C)]
pub struct Descriptor {
    uri: *const c_char,
    instantiate:
        unsafe extern "C" fn(*const Self, f64, *const c_char, *const *const c_void) -> Handle,
    connect_port: unsafe extern "C" fn(Handle, u32, *mut c_void),
    activate: unsafe extern "C" fn(Handle),
    run: unsafe extern "C" fn(Handle, u32),
    deactivate: Option<unsafe extern "C" fn(Handle)>,
    cleanup: unsafe extern "C" fn(Handle),
    extension_data: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
}
// Immutable function table and pointer to one static C string.
unsafe impl Sync for Descriptor {}

static DESCRIPTOR: Descriptor = Descriptor {
    uri: c"https://sevenpitch.dev/ns/hay-comp".as_ptr(),
    instantiate,
    connect_port,
    activate,
    run,
    deactivate: None,
    cleanup,
    extension_data: None,
};

#[unsafe(no_mangle)]
pub extern "C" fn lv2_descriptor(index: u32) -> *const Descriptor {
    if index == 0 { &DESCRIPTOR } else { ptr::null() }
}

struct Instance {
    comp: Compressor,
    ports: [*mut f32; 30],
}

unsafe extern "C" fn instantiate(
    _: *const Descriptor,
    rate: f64,
    _: *const c_char,
    _: *const *const c_void,
) -> Handle {
    let Ok(spec) = ProcessSpec::new(rate) else {
        return ptr::null_mut();
    };
    if !(8000.0..=384000.0).contains(&rate) {
        return ptr::null_mut();
    }
    Box::into_raw(Box::new(Instance {
        comp: Compressor::new(spec),
        ports: [ptr::null_mut(); 30],
    }))
    .cast()
}

// LV2 owns the port buffers and serializes connect, activate, run and cleanup for each instance.
unsafe extern "C" fn connect_port(handle: Handle, index: u32, data: *mut c_void) {
    let state = unsafe { &mut *handle.cast::<Instance>() };
    if let Some(slot) = state.ports.get_mut(index as usize) {
        *slot = data.cast();
    }
}
unsafe extern "C" fn activate(handle: Handle) {
    unsafe {
        (*handle.cast::<Instance>()).comp.reset();
    }
}
unsafe extern "C" fn cleanup(handle: Handle) {
    unsafe {
        drop(Box::from_raw(handle.cast::<Instance>()));
    }
}

unsafe extern "C" fn run(handle: Handle, count: u32) {
    let Instance { comp, ports: p } = unsafe { &mut *handle.cast::<Instance>() };
    let scalar = |i: usize, fallback: f32| {
        if p[i].is_null() {
            return fallback;
        }
        let v = unsafe { p[i].read() };
        if v.is_finite() { v } else { fallback }
    };
    for (i, s) in Compressor::INFO.parameters.iter().enumerate() {
        let value = scalar(6 + i, s.default).clamp(s.min, s.max);
        let _ = comp.set_parameter(s.id, value);
    }
    let path = match scalar(25, 0.).round() as i32 {
        1 => Path::Reduction,
        2 => Path::Instant,
        _ => Path::Level,
    };
    comp.configure_detector(path, scalar(26, 0.));
    let external = scalar(29, 0.) >= 0.5 && !p[4].is_null() && !p[5].is_null();
    let mut gr = 0_f32;
    let mut main = [[0.; 2]; 256];
    let mut key = main;
    if p[..4].iter().all(|port| !port.is_null()) {
        for start in (0..count as usize).step_by(main.len()) {
            let len = main.len().min(count as usize - start);
            // LV2 allows a host to alias inputs and outputs. Stage both channels before writing.
            for i in 0..len {
                unsafe {
                    main[i] = [*p[0].add(start + i), *p[1].add(start + i)];
                    if external {
                        key[i] = [*p[4].add(start + i), *p[5].add(start + i)];
                    }
                }
            }
            comp.process_sidechain(&mut main[..len], external.then_some(&key[..len]));
            gr = gr.max(comp.gain_reduction_db());
            for (i, frame) in main[..len].iter().enumerate() {
                unsafe {
                    *p[2].add(start + i) = frame[0];
                    *p[3].add(start + i) = frame[1];
                }
            }
        }
    }
    for (i, v) in [(27, gr), (28, comp.latency_frames() as f32)] {
        if !p[i].is_null() {
            unsafe {
                p[i].write(v);
            }
        }
    }
}

#[cfg(test)]
#[path = "hay_comp_lv2/tests.rs"]
mod tests;
