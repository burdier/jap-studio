//! CLAP stepped parameters are plain integers. The shared engine stores 0..1.
use super::{abi::*, name, process};
use lab440_engine::{PARAMS, Param};
use std::{
    ffi::{CStr, c_char, c_void},
    ptr,
};

pub(super) static PARAM_EXT: Params = Params {
    count,
    info,
    value,
    text,
    parse,
    flush,
};
const STEPPED: u32 = 1;
const AUTOMATABLE: u32 = 1 << 5;
const ENUM: u32 = 1 << 16;

fn param(id: u32) -> Option<&'static Param> {
    PARAMS.iter().find(|p| p.id == id)
}
pub(super) fn plain(p: &Param, x: f64) -> f64 {
    if p.steps == 0 {
        x
    } else {
        (x * f64::from(p.steps)).round()
    }
}
pub(super) fn normalized(id: u32, x: f64) -> Option<f64> {
    if !x.is_finite() {
        return None;
    }
    let p = param(id)?;
    Some(if p.steps == 0 {
        x.clamp(0., 1.)
    } else {
        (x.trunc() / f64::from(p.steps)).clamp(0., 1.)
    })
}
extern "C" fn count(_: &Plugin) -> u32 {
    PARAMS.len() as u32
}
unsafe extern "C" fn info(_: &Plugin, index: u32, out: *mut ParamInfo) -> bool {
    let Some(p) = PARAMS.get(index as usize) else {
        return false;
    };
    if out.is_null() {
        return false;
    }
    let mut flags = AUTOMATABLE;
    if p.steps > 0 {
        flags |= STEPPED;
    }
    if p.id == 0 {
        flags |= ENUM;
    }
    unsafe {
        out.write(ParamInfo {
            id: p.id,
            flags,
            cookie: ptr::null_mut(),
            name: name(p.name),
            module: [0; 1024],
            min: 0.,
            max: f64::from(p.steps.max(1)),
            default: plain(p, p.default_value()),
        })
    }
    true
}
unsafe extern "C" fn value(plugin: &Plugin, id: u32, out: *mut f64) -> bool {
    let Some(p) = param(id) else { return false };
    if out.is_null() {
        return false;
    }
    unsafe { out.write(plain(p, plugin.instance().main_state().get(id))) };
    true
}
unsafe extern "C" fn text(
    _: &Plugin,
    id: u32,
    value: f64,
    out: *mut c_char,
    capacity: u32,
) -> bool {
    let Some(p) = param(id) else { return false };
    if out.is_null() || capacity == 0 || !value.is_finite() {
        return false;
    }
    let number;
    let label = if let Some(label) = p.step_label(value as u32) {
        label
    } else {
        number = if p.steps > 0 {
            format!("{:.0}", value + f64::from(p.step_offset()))
        } else {
            format!("{:.3}%", value * 100.)
        };
        &number
    };
    let mut len = label.len().min((capacity - 1) as usize);
    while !label.is_char_boundary(len) {
        len -= 1
    }
    unsafe {
        ptr::copy_nonoverlapping(label.as_ptr().cast(), out, len);
        out.add(len).write(0);
    }
    true
}
unsafe extern "C" fn parse(_: &Plugin, id: u32, text: *const c_char, out: *mut f64) -> bool {
    let Some(p) = param(id) else { return false };
    if text.is_null() || out.is_null() {
        return false;
    }
    let Ok(label) = unsafe { CStr::from_ptr(text) }.to_str() else {
        return false;
    };
    let label = label.trim();
    let x = if p.steps > 0 {
        let Some(step) = p.parse_step(label) else {
            return false;
        };
        f64::from(step)
    } else {
        let Ok(v) = label.trim_end_matches('%').trim().parse::<f64>() else {
            return false;
        };
        v * 0.01
    };
    if !(0.0..=f64::from(p.steps.max(1))).contains(&x) {
        return false;
    }
    unsafe { out.write(x) };
    true
}
unsafe extern "C" fn flush(plugin: &Plugin, input: *const Input, events: *const c_void) {
    process::run(plugin.instance(), input, events, None)
}
