//! VST3 hosting adapter. The host owns stereo output and the editor frame.
//! No Jap transport, audio device, or window is needed.
#![allow(non_snake_case)]
// DefaultEnumType in the generated SDK is signed on Windows and unsigned on Unix.
#![allow(clippy::unnecessary_cast)]
use std::ffi::{c_char, c_void};
use std::ptr;
use vst3::{
    Class, ComRef, ComWrapper,
    Steinberg::{Vst::*, *},
    uid,
};

mod controller;
mod process;
mod processor;
mod state;
#[cfg(target_os = "linux")]
mod view;

use controller::Controller;
use processor::Processor;

// Persistent identifiers. Session recall depends on these remaining stable.
const COMPONENT: TUID = uid(0x43502a33, 0x48ee4fc1, 0xbc6dd1ae, 0xaa595bc4);
const EDITOR: TUID = uid(0x5bc5652a, 0x45e04393, 0x9b869971, 0xb5398536);
const NAME: &str = "Lab 440";
const VENDOR: &str = "Sevenpitch";

fn ascii(out: &mut [c_char], text: &str) {
    out.fill(0);
    let max = out.len().saturating_sub(1);
    for (cell, byte) in out.iter_mut().take(max).zip(text.bytes()) {
        *cell = byte as c_char;
    }
}

fn wide(out: &mut [TChar], text: &str) {
    out.fill(0);
    let max = out.len().saturating_sub(1);
    for (cell, unit) in out.iter_mut().take(max).zip(text.encode_utf16()) {
        *cell = unit as TChar;
    }
}

struct Factory;

impl Class for Factory {
    type Interfaces = (IPluginFactory2,);
}

impl IPluginFactoryTrait for Factory {
    unsafe fn getFactoryInfo(&self, info: *mut PFactoryInfo) -> tresult {
        if info.is_null() {
            return kInvalidArgument;
        }
        let mut f: PFactoryInfo = unsafe { std::mem::zeroed() };
        ascii(&mut f.vendor, VENDOR);
        ascii(&mut f.url, "https://sevenpitch.dev");
        unsafe { info.write(f) };
        kResultOk
    }

    unsafe fn countClasses(&self) -> i32 {
        2
    }

    unsafe fn getClassInfo(&self, i: i32, out: *mut PClassInfo) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        let (cid, category) = match i {
            0 => (COMPONENT, "Audio Module Class"),
            1 => (EDITOR, "Component Controller Class"),
            _ => return kInvalidArgument,
        };
        let mut f: PClassInfo = unsafe { std::mem::zeroed() };
        f.cid = cid;
        f.cardinality = PClassInfo_::ClassCardinality_::kManyInstances as i32;
        ascii(&mut f.category, category);
        ascii(&mut f.name, NAME);
        unsafe { out.write(f) };
        kResultOk
    }

    unsafe fn createInstance(
        &self,
        cid: FIDString,
        iid: FIDString,
        obj: *mut *mut c_void,
    ) -> tresult {
        if obj.is_null() {
            return kInvalidArgument;
        }
        unsafe { obj.write(ptr::null_mut()) };
        if cid.is_null() || iid.is_null() {
            return kInvalidArgument;
        }
        let id = unsafe { cid.cast::<TUID>().read() };
        let instance = if id == COMPONENT {
            ComWrapper::new(Processor::new()).to_com_ptr::<FUnknown>()
        } else if id == EDITOR {
            ComWrapper::new(Controller::new()).to_com_ptr::<FUnknown>()
        } else {
            return kNoInterface;
        };
        let Some(instance) = instance else {
            return kNoInterface;
        };
        let p = instance.as_ptr();
        // queryInterface adds the host's reference before the local wrapper drops.
        unsafe { ((*(*p).vtbl).queryInterface)(p, iid.cast::<TUID>(), obj) }
    }
}

impl IPluginFactory2Trait for Factory {
    unsafe fn getClassInfo2(&self, i: i32, out: *mut PClassInfo2) -> tresult {
        if out.is_null() {
            return kInvalidArgument;
        }
        let mut basic: PClassInfo = unsafe { std::mem::zeroed() };
        if unsafe { self.getClassInfo(i, &mut basic) } != kResultOk {
            return kInvalidArgument;
        }
        let mut f: PClassInfo2 = unsafe { std::mem::zeroed() };
        f.cid = basic.cid;
        f.name = basic.name;
        f.category = basic.category;
        f.cardinality = basic.cardinality;
        if i == 0 {
            ascii(&mut f.subCategories, "Instrument|Synth");
        }
        ascii(&mut f.vendor, VENDOR);
        ascii(&mut f.version, env!("CARGO_PKG_VERSION"));
        ascii(&mut f.sdkVersion, "VST 3.8.0");
        unsafe { out.write(f) };
        kResultOk
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn GetPluginFactory() -> *mut IPluginFactory {
    ComWrapper::new(Factory)
        .to_com_ptr::<IPluginFactory>()
        .map_or(ptr::null_mut(), |p| p.into_raw())
}

#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub extern "system" fn ModuleEntry(_handle: *mut c_void) -> bool {
    true
}
#[cfg(target_os = "linux")]
#[unsafe(no_mangle)]
pub extern "system" fn ModuleExit() -> bool {
    true
}
#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
pub extern "system" fn InitDll() -> bool {
    true
}
#[cfg(target_os = "windows")]
#[unsafe(no_mangle)]
pub extern "system" fn ExitDll() -> bool {
    true
}
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "system" fn bundleEntry(_bundle: *mut c_void) -> bool {
    true
}
#[cfg(target_os = "macos")]
#[unsafe(no_mangle)]
pub extern "system" fn bundleExit() -> bool {
    true
}
