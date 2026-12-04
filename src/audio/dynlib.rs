//! Cross-platform dynamic loader (.so on Linux, .dylib on macOS, .dll on Windows).
//! No external dependencies: uses `dlopen/dlsym/dlclose` on Unix and `kernel32` on Windows.
#[cfg(target_os = "macos")]
use std::ffi::CString;
use std::ffi::{CStr, c_void};
#[cfg(any(target_os = "macos", test))]
use std::path::{Path, PathBuf};

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryA(lp_lib_file_name: *const std::ffi::c_char) -> *mut c_void;
    fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const std::ffi::c_char) -> *mut c_void;
    fn FreeLibrary(h_lib_module: *mut c_void) -> i32;
    fn GetLastError() -> u32;
}

#[cfg(unix)]
use std::sync::Mutex;

#[cfg(unix)]
// Serialize dyld/dlopen/dlerror/dlclose state transitions across test and export threads.
static UNIX_DL_LOCK: Mutex<()> = Mutex::new(());

pub(crate) struct DynLib(*mut c_void);

// Shared library handles are transferred to preparation workers or closed on drop.
unsafe impl Send for DynLib {}
unsafe impl Sync for DynLib {}

impl DynLib {
    pub fn open(name: &CStr) -> Result<Self, String> {
        #[cfg(unix)]
        {
            let _guard = UNIX_DL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
            let _ = unsafe { libc::dlerror() };
            if let Some(handle) = unsafe { dlopen_path(name) } {
                return Ok(Self(handle));
            }
            #[cfg(target_os = "macos")]
            if let Ok(filename) = name.to_str()
                && !filename.contains('/')
            {
                let exe_dir = std::env::current_exe()
                    .ok()
                    .and_then(|exe| exe.parent().map(Path::to_path_buf));
                for candidate in macos_library_candidates(exe_dir.as_deref(), filename) {
                    if let Ok(c_path) = CString::new(candidate.to_string_lossy().as_bytes())
                        && let Some(handle) = unsafe { dlopen_path(&c_path) }
                    {
                        return Ok(Self(handle));
                    }
                }
            }
            let error = unsafe { libc::dlerror() };
            let detail = if error.is_null() {
                "dlopen failed".into()
            } else {
                unsafe { CStr::from_ptr(error) }
                    .to_string_lossy()
                    .into_owned()
            };
            Err(format!(
                "Failed to load {}: {detail}",
                name.to_string_lossy()
            ))
        }
        #[cfg(windows)]
        {
            let handle = unsafe { LoadLibraryA(name.as_ptr()) };
            if handle.is_null() {
                let code = unsafe { GetLastError() };
                Err(format!(
                    "Failed to load {} (Win32 error {code})",
                    name.to_string_lossy()
                ))
            } else {
                Ok(Self(handle))
            }
        }
        #[cfg(not(any(unix, windows)))]
        {
            Err(format!(
                "Dynamic loading is not supported on this platform ({})",
                name.to_string_lossy()
            ))
        }
    }

    pub fn raw(&self) -> *mut c_void {
        self.0
    }

    /// Returns the raw handle, transferring ownership to the caller (`Drop` will not run).
    pub fn into_raw(self) -> *mut c_void {
        let ptr = self.0;
        std::mem::forget(self);
        ptr
    }

    /// The caller must use the exact C signature and must not use the symbol after closing the library.
    pub unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T, String> {
        unsafe { symbol_raw(self.0, name) }
    }
}

pub(crate) unsafe fn symbol_raw<T: Copy>(handle: *mut c_void, name: &CStr) -> Result<T, String> {
    #[cfg(unix)]
    let pointer = {
        let _guard = UNIX_DL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe { libc::dlsym(handle, name.as_ptr()) }
    };
    #[cfg(windows)]
    let pointer = unsafe { GetProcAddress(handle, name.as_ptr()) };
    #[cfg(not(any(unix, windows)))]
    let pointer: *mut c_void = std::ptr::null_mut();

    if pointer.is_null() {
        return Err(format!("Missing C symbol: {}", name.to_string_lossy()));
    }
    assert_eq!(std::mem::size_of::<T>(), std::mem::size_of_val(&pointer));
    Ok(unsafe { std::mem::transmute_copy(&pointer) })
}

pub(crate) unsafe fn close_raw(handle: *mut c_void) {
    if handle.is_null() {
        return;
    }
    #[cfg(unix)]
    {
        let _guard = UNIX_DL_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            libc::dlclose(handle);
        }
    }
    #[cfg(windows)]
    unsafe {
        let _ = FreeLibrary(handle);
    }
}

impl Drop for DynLib {
    fn drop(&mut self) {
        unsafe { close_raw(self.0) };
    }
}

#[cfg(unix)]
unsafe fn dlopen_path(path: &CStr) -> Option<*mut c_void> {
    let handle = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LOCAL | libc::RTLD_NOW) };
    (!handle.is_null()).then_some(handle)
}

#[cfg(any(target_os = "macos", test))]
fn macos_library_candidates(exe_dir: Option<&Path>, filename: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(dir) = exe_dir {
        paths.push(dir.join("../Frameworks").join(filename));
        paths.push(dir.join("lib").join(filename));
        paths.push(dir.join(filename));
    }
    paths.push(Path::new("/opt/homebrew/lib").join(filename));
    paths.push(Path::new("/usr/local/lib").join(filename));
    paths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_library_candidates_prioritizes_bundle_and_homebrew() {
        let candidates = macos_library_candidates(
            Some(Path::new("/Applications/JapStudio.app/Contents/MacOS")),
            "libsndfile.1.dylib",
        );
        assert_eq!(
            candidates,
            vec![
                PathBuf::from(
                    "/Applications/JapStudio.app/Contents/MacOS/../Frameworks/libsndfile.1.dylib"
                ),
                PathBuf::from("/Applications/JapStudio.app/Contents/MacOS/lib/libsndfile.1.dylib"),
                PathBuf::from("/Applications/JapStudio.app/Contents/MacOS/libsndfile.1.dylib"),
                PathBuf::from("/opt/homebrew/lib/libsndfile.1.dylib"),
                PathBuf::from("/usr/local/lib/libsndfile.1.dylib"),
            ]
        );
    }

    #[test]
    fn missing_library_returns_error_without_leaking_stale_state() {
        let first = DynLib::open(c"libhay_does_not_exist_test.so");
        let second = DynLib::open(c"libhay_does_not_exist_test.so");
        assert!(first.is_err());
        assert!(second.is_err());
    }
}
