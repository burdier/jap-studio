//! Worker-local dynamic loading, matching FluidSynth. No raw pointer escapes its adapter.
use crate::audio::dynlib::DynLib;
use std::ffi::CStr;

pub(super) struct Library(DynLib);

impl Library {
    pub fn open(name: &CStr) -> Result<Self, String> {
        DynLib::open(name).map(Self)
    }

    /// The caller must use the exact C signature and must not use the symbol after Library drops.
    pub unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T, String> {
        unsafe { self.0.symbol(name) }
    }
}
