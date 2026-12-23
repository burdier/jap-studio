//! CLAP gui and timer-support, matching the 1.2 headers. We embed in the
//! host's X11 window and do not offer an independent floating window.
use super::abi::{Host, Plugin};
use std::ffi::{c_char, c_ulong};

#[repr(C)]
pub struct Window {
    pub api: *const c_char,
    pub x11: c_ulong,
}

#[repr(C)]
pub struct ResizeHints {
    pub horizontal: bool,
    pub vertical: bool,
    pub preserve_aspect_ratio: bool,
    pub aspect_ratio_width: u32,
    pub aspect_ratio_height: u32,
}

#[repr(C)]
pub struct Gui {
    pub supported: unsafe extern "C" fn(&Plugin, *const c_char, bool) -> bool,
    pub preferred: unsafe extern "C" fn(&Plugin, *mut *const c_char, *mut bool) -> bool,
    pub create: unsafe extern "C" fn(&Plugin, *const c_char, bool) -> bool,
    pub destroy: extern "C" fn(&Plugin),
    pub set_scale: extern "C" fn(&Plugin, f64) -> bool,
    pub get_size: unsafe extern "C" fn(&Plugin, *mut u32, *mut u32) -> bool,
    pub can_resize: extern "C" fn(&Plugin) -> bool,
    pub resize_hints: unsafe extern "C" fn(&Plugin, *mut ResizeHints) -> bool,
    pub adjust_size: unsafe extern "C" fn(&Plugin, *mut u32, *mut u32) -> bool,
    pub set_size: extern "C" fn(&Plugin, u32, u32) -> bool,
    pub set_parent: unsafe extern "C" fn(&Plugin, *const Window) -> bool,
    pub set_transient: extern "C" fn(&Plugin, *const Window) -> bool,
    pub suggest_title: extern "C" fn(&Plugin, *const c_char),
    pub show: extern "C" fn(&Plugin) -> bool,
    pub hide: extern "C" fn(&Plugin) -> bool,
}

#[repr(C)]
pub struct HostTimers {
    pub register: unsafe extern "C" fn(*const Host, u32, *mut u32) -> bool,
    pub unregister: unsafe extern "C" fn(*const Host, u32) -> bool,
}

#[repr(C)]
pub struct Timers {
    pub on_timer: extern "C" fn(&Plugin, u32),
}
