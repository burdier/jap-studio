//! libsoxr 0.1 (LGPL-2.1-or-later). Offline VHQ resampling of in-memory sources.
use super::native::Library;
use elevate::StereoFrame;
use libc::{c_char, c_ulong, c_void};
use std::ffi::CStr;

#[repr(C)]
struct Quality {
    precision: f64,
    phase: f64,
    passband: f64,
    stopband: f64,
    reserved: *mut c_void,
    flags: c_ulong,
}

pub(crate) fn resample(
    input: &[StereoFrame],
    from: u32,
    to: u32,
) -> Result<Vec<StereoFrame>, String> {
    if !(1000..=768_000).contains(&from) || !(1000..=768_000).contains(&to) {
        return Err("Invalid source sample rate".into());
    }
    #[cfg(target_os = "linux")]
    let candidates: &[&CStr] = &[c"libsoxr.so.0", c"libsoxr.so"];
    #[cfg(target_os = "macos")]
    let candidates: &[&CStr] = &[c"libsoxr.0.dylib", c"libsoxr.dylib"];
    #[cfg(target_os = "windows")]
    let candidates: &[&CStr] = &[c"libsoxr.dll", c"soxr.dll"];
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let candidates: &[&CStr] = &[];
    let library = candidates
        .iter()
        .find_map(|name| Library::open(name).ok())
        .ok_or("libsoxr library was not found on the system")?;
    let length = (input.len() as u128 * to as u128).div_ceil(from as u128);
    let length = usize::try_from(length).map_err(|_| "Audio is too long")?;
    let capacity = length.checked_add(32).ok_or("Audio is too long")?;
    let mut output = Vec::new();
    output
        .try_reserve_exact(capacity)
        .map_err(|e| e.to_string())?;
    output.resize(capacity, [0.0; 2]);
    // SAFETY: soxr.h ABI. [f32; 2] is contiguous interleaved stereo; lengths are in frames.
    unsafe {
        let quality: unsafe extern "C" fn(c_ulong, c_ulong) -> Quality =
            library.symbol(c"soxr_quality_spec")?;
        let convert: unsafe extern "C" fn(
            f64,
            f64,
            u32,
            *const c_void,
            usize,
            *mut usize,
            *mut c_void,
            usize,
            *mut usize,
            *const c_void,
            *const Quality,
            *const c_void,
        ) -> *const c_char = library.symbol(c"soxr_oneshot")?;
        let quality = quality(6, 0); // SOXR_VHQ; linear phase, no dither in float.
        let (mut consumed, mut produced) = (0, 0);
        let error = convert(
            from as f64,
            to as f64,
            2,
            input.as_ptr().cast(),
            input.len(),
            &mut consumed,
            output.as_mut_ptr().cast(),
            capacity,
            &mut produced,
            std::ptr::null(),
            &quality,
            std::ptr::null(),
        );
        if !error.is_null() {
            return Err(CStr::from_ptr(error).to_string_lossy().into_owned());
        }
        if consumed != input.len() {
            return Err("libsoxr did not consume the entire source".into());
        }
        if produced > capacity
            || produced.abs_diff(length) > 1
            || (produced == 0 && !input.is_empty())
        {
            return Err("libsoxr returned an incomplete or oversized conversion".into());
        }
        output.truncate(produced);
        if !output
            .iter()
            .flatten()
            .copied()
            .all(crate::audio::safety::valid_bus_sample)
        {
            return Err("Invalid resampled signal".into());
        }
    }
    Ok(output)
}
