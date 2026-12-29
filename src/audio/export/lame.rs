//! LAME 3.100 (LGPL): normalized float, CBR/VBR, flush, and delay/padding tag.
use super::native::Library;
use elevate::export::{ExportOptions, Mp3Mode};
use libc::{c_int, c_void};
use std::{
    fs::File,
    io::{Seek, SeekFrom, Write},
    sync::{Mutex, MutexGuard},
};

// LAME 3.100 initializes global lookup tables inside `lame_init_params` without an internal
// mutex; serialize offline encoder calls so parallel exports and tests never race.
static LAME_LOCK: Mutex<()> = Mutex::new(());

fn lock_lame() -> MutexGuard<'static, ()> {
    LAME_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) struct Writer {
    handle: *mut c_void,
    encode:
        unsafe extern "C" fn(*mut c_void, *const f32, *const f32, c_int, *mut u8, c_int) -> c_int,
    flush: unsafe extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int,
    tag: unsafe extern "C" fn(*const c_void, *mut u8, usize) -> usize,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    file: File,
    channels: usize,
    left: Vec<f32>,
    right: Vec<f32>,
    output: Vec<u8>,
    _library: Library,
}

impl Writer {
    pub fn new(file: File, options: &ExportOptions) -> Result<Self, String> {
        #[cfg(target_os = "linux")]
        let candidates: &[&std::ffi::CStr] = &[c"libmp3lame.so.0", c"libmp3lame.so"];
        #[cfg(target_os = "macos")]
        let candidates: &[&std::ffi::CStr] = &[c"libmp3lame.0.dylib", c"libmp3lame.dylib"];
        #[cfg(target_os = "windows")]
        let candidates: &[&std::ffi::CStr] = &[c"libmp3lame.dll", c"mp3lame.dll"];
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        let candidates: &[&std::ffi::CStr] = &[];
        let library = candidates
            .iter()
            .find_map(|name| Library::open(name).ok())
            .ok_or("LAME (MP3) library not found on the system")?;
        // SAFETY: signatures from lame.h. All symbols are resolved before creating the handle.
        unsafe {
            let init: unsafe extern "C" fn() -> *mut c_void = library.symbol(c"lame_init")?;
            let init_params: unsafe extern "C" fn(*mut c_void) -> c_int =
                library.symbol(c"lame_init_params")?;
            let encode = library.symbol(c"lame_encode_buffer_ieee_float")?;
            let flush = library.symbol(c"lame_encode_flush")?;
            let tag = library.symbol(c"lame_get_lametag_frame")?;
            let close: unsafe extern "C" fn(*mut c_void) -> c_int =
                library.symbol(c"lame_close")?;
            let channels = if options.mono { 1 } else { 2 };
            let handle = {
                let _guard = lock_lame();
                let handle = init();
                if handle.is_null() {
                    return Err("LAME: failed to create encoder".into());
                }
                let config = || -> Result<(), String> {
                    for (name, value) in [
                        (c"lame_set_in_samplerate", options.sample_rate as c_int),
                        (c"lame_set_out_samplerate", options.sample_rate as c_int),
                        (c"lame_set_num_channels", channels as c_int),
                        (c"lame_set_quality", 2),
                        (c"lame_set_bWriteVbrTag", 1),
                    ] {
                        set_param(&library, handle, name, value)?;
                    }
                    match options.mp3 {
                        Mp3Mode::Cbr(kbps) => {
                            set_param(&library, handle, c"lame_set_VBR", 0)?;
                            set_param(&library, handle, c"lame_set_brate", kbps as c_int)?;
                        }
                        Mp3Mode::Vbr(q) => {
                            set_param(&library, handle, c"lame_set_VBR", 4)?;
                            set_param(&library, handle, c"lame_set_VBR_q", q as c_int)?;
                        }
                    }
                    if init_params(handle) < 0 {
                        return Err("LAME: incompatible parameters".into());
                    }
                    Ok(())
                };
                if let Err(err) = config() {
                    close(handle);
                    return Err(err);
                }
                handle
            };
            Ok(Self {
                handle,
                encode,
                flush,
                tag,
                close,
                file,
                channels,
                left: Vec::new(),
                right: Vec::new(),
                output: vec![0; 16_384],
                _library: library,
            })
        }
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        if samples.len() % self.channels != 0 {
            return Err("Incomplete MP3 block".into());
        }
        let frames = samples.len() / self.channels;
        if frames > 4096 {
            return Err("MP3 block too large".into());
        }
        self.left.clear();
        self.right.clear();
        for frame in samples.chunks_exact(self.channels) {
            self.left.push(frame[0].clamp(-1.0, 1.0));
            self.right.push(frame[self.channels - 1].clamp(-1.0, 1.0));
        }
        let count = {
            let _guard = lock_lame();
            unsafe {
                (self.encode)(
                    self.handle,
                    self.left.as_ptr(),
                    self.right.as_ptr(),
                    frames as c_int,
                    self.output.as_mut_ptr(),
                    self.output.len() as c_int,
                )
            }
        };
        self.write_encoded(count)
    }

    fn write_encoded(&mut self, count: c_int) -> Result<(), String> {
        if count < 0 {
            return Err(format!("LAME: encoding error {count}"));
        }
        let bytes = self
            .output
            .get(..count as usize)
            .ok_or("LAME returned more bytes than its buffer")?;
        self.file.write_all(bytes).map_err(|e| e.to_string())
    }

    pub fn finish(mut self) -> Result<(), String> {
        let count = {
            let _guard = lock_lame();
            unsafe {
                (self.flush)(
                    self.handle,
                    self.output.as_mut_ptr(),
                    self.output.len() as c_int,
                )
            }
        };
        self.write_encoded(count)?;
        let size = {
            let _guard = lock_lame();
            unsafe { (self.tag)(self.handle, self.output.as_mut_ptr(), self.output.len()) }
        };
        if size > self.output.len() {
            return Err("LAME tag larger than output buffer".into());
        }
        if size > 0 {
            // We do not write ID3 before audio: the reserved frame sits at offset zero.
            self.file
                .seek(SeekFrom::Start(0))
                .map_err(|e| e.to_string())?;
            self.file
                .write_all(&self.output[..size])
                .map_err(|e| e.to_string())?;
        }
        self.file.sync_all().map_err(|e| e.to_string())
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        let _guard = lock_lame();
        unsafe {
            (self.close)(self.handle);
        }
    }
}

unsafe fn set_param(
    library: &Library,
    handle: *mut c_void,
    name: &std::ffi::CStr,
    value: c_int,
) -> Result<(), String> {
    let set: unsafe extern "C" fn(*mut c_void, c_int) -> c_int = unsafe { library.symbol(name)? };
    if unsafe { set(handle, value) } < 0 {
        return Err(format!("LAME rejected {}={value}", name.to_string_lossy()));
    }
    Ok(())
}
