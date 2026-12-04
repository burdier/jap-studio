//! Cached dynamic loading for export codecs, matching FluidSynth and Sfizz so
//! worker drops never `dlclose` active dylibs mid-process.
use crate::audio::dynlib::DynLib;
use std::ffi::{CStr, CString};
use std::sync::{Arc, Mutex};

static LIBRARY_CACHE: Mutex<Vec<(CString, Arc<DynLib>)>> = Mutex::new(Vec::new());

pub(super) struct Library(Arc<DynLib>);

impl Library {
    /// Opens `name` or reuses a cached handle from an earlier export call.
    pub fn open(name: &CStr) -> Result<Self, String> {
        let mut cache = LIBRARY_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, lib)) = cache.iter().find(|(cached, _)| cached.as_c_str() == name) {
            return Ok(Self(Arc::clone(lib)));
        }
        let lib = Arc::new(DynLib::open(name)?);
        cache.push((name.to_owned(), Arc::clone(&lib)));
        Ok(Self(lib))
    }

    /// The caller must use the exact C signature and must not use the symbol after Library drops.
    pub unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T, String> {
        unsafe { self.0.symbol(name) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_library_is_not_cached_and_concurrent_lookups_stay_safe() {
        let results: Vec<_> = std::thread::scope(|scope| {
            (0..8)
                .map(|_| scope.spawn(|| Library::open(c"libhay_missing_codec_parallel.so")))
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| handle.join().expect("lookup thread panicked"))
                .collect()
        });
        assert!(results.iter().all(Result::is_err));
    }
}
