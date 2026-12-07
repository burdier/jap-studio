//! Linux Xlib ABI. Dedicated connection for the editor thread; library is already present via GPUI.
use libc::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::{
    ffi::{CStr, CString},
    ptr,
    rc::Rc,
};
pub(super) type Display = c_void;

// Opaque background for ARGB visuals. 24-bit visuals use only the RGB channels.
const EDITOR_BACKGROUND_PIXEL: c_ulong = 0xff20_2224;
#[repr(C)]
struct WmHints {
    flags: c_long,
    input: c_int,
    initial_state: c_int,
    icon_pixmap: c_ulong,
    icon_window: c_ulong,
    icon_x: c_int,
    icon_y: c_int,
    icon_mask: c_ulong,
    window_group: c_ulong,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Header {
    pub kind: c_int,
    serial: c_ulong,
    send: c_int,
    display: *mut Display,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Client {
    pub header: Header,
    pub window: c_ulong,
    pub message_type: c_ulong,
    pub format: c_int,
    pub data: [c_long; 5],
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Configure {
    pub header: Header,
    pub event: c_ulong,
    pub window: c_ulong,
    pub x: c_int,
    pub y: c_int,
    pub width: c_int,
    pub height: c_int,
    border: c_int,
    above: c_ulong,
    override_redirect: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Key {
    pub header: Header,
    pub window: c_ulong,
    root: c_ulong,
    subwindow: c_ulong,
    pub time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    pub state: c_uint,
    pub keycode: c_uint,
    same_screen: c_int,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Focus {
    pub header: Header,
    pub window: c_ulong,
    pub mode: c_int,
    pub detail: c_int,
}
#[repr(C)]
pub(super) union Event {
    pub kind: c_int,
    pub client: Client,
    pub configure: Configure,
    pub key: Key,
    pub focus: Focus,
    pad: [c_long; 24],
}
pub(super) struct X11 {
    library: *mut c_void,
    pub display: *mut Display,
    pub window: c_ulong,
    pub delete: c_ulong,
    pub protocols: c_ulong,
    pub resize: unsafe extern "C" fn(*mut Display, c_ulong, c_uint, c_uint) -> c_int,
    pub map: unsafe extern "C" fn(*mut Display, c_ulong) -> c_int,
    focus: unsafe extern "C" fn(*mut Display, c_ulong, c_int, c_ulong) -> c_int,
    pub flush: unsafe extern "C" fn(*mut Display) -> c_int,
    sync: unsafe extern "C" fn(*mut Display, c_int) -> c_int,
    pending: unsafe extern "C" fn(*mut Display) -> c_int,
    next: unsafe extern "C" fn(*mut Display, *mut Event) -> c_int,
    lookup: unsafe extern "C" fn(*mut Key, *mut c_char, c_int, *mut c_ulong, *mut c_void) -> c_int,
    keysym_to_keycode: unsafe extern "C" fn(*mut Display, c_ulong) -> u8,
    grab_key:
        unsafe extern "C" fn(*mut Display, c_int, c_uint, c_ulong, c_int, c_int, c_int) -> c_int,
    ungrab_key: unsafe extern "C" fn(*mut Display, c_int, c_uint, c_ulong) -> c_int,
    destroy: unsafe extern "C" fn(*mut Display, c_ulong) -> c_int,
    close: unsafe extern "C" fn(*mut Display) -> c_int,
}
impl X11 {
    pub fn open(title: &str, width: u32, height: u32) -> Result<Rc<Self>, String> {
        unsafe {
            let library = libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if library.is_null() {
                return Err("libX11 was not found for the VST3 editor".into());
            }
            let result = Self::from_library(library, title, width, height);
            if result.is_err() {
                libc::dlclose(library);
            }
            result.map(Rc::new)
        }
    }
    unsafe fn from_library(
        library: *mut c_void,
        title: &str,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        unsafe {
            let title = CString::new(title).map_err(|e| e.to_string())?;
            let open: unsafe extern "C" fn(*const c_char) -> *mut Display =
                symbol(library, c"XOpenDisplay")?;
            let root: unsafe extern "C" fn(*mut Display) -> c_ulong =
                symbol(library, c"XDefaultRootWindow")?;
            let create: unsafe extern "C" fn(
                *mut Display,
                c_ulong,
                c_int,
                c_int,
                c_uint,
                c_uint,
                c_uint,
                c_ulong,
                c_ulong,
            ) -> c_ulong = symbol(library, c"XCreateSimpleWindow")?;
            let select: unsafe extern "C" fn(*mut Display, c_ulong, c_long) -> c_int =
                symbol(library, c"XSelectInput")?;
            let name: unsafe extern "C" fn(*mut Display, c_ulong, *const c_char) -> c_int =
                symbol(library, c"XStoreName")?;
            let change_property: unsafe extern "C" fn(
                *mut Display,
                c_ulong,
                c_ulong,
                c_ulong,
                c_int,
                c_int,
                *const u8,
                c_int,
            ) -> c_int = symbol(library, c"XChangeProperty")?;
            let atom: unsafe extern "C" fn(*mut Display, *const c_char, c_int) -> c_ulong =
                symbol(library, c"XInternAtom")?;
            let protocols: unsafe extern "C" fn(
                *mut Display,
                c_ulong,
                *mut c_ulong,
                c_int,
            ) -> c_int = symbol(library, c"XSetWMProtocols")?;
            let detectable: unsafe extern "C" fn(*mut Display, c_int, *mut c_int) -> c_int =
                symbol(library, c"XkbSetDetectableAutoRepeat")?;
            let alloc_wm_hints: unsafe extern "C" fn() -> *mut WmHints =
                symbol(library, c"XAllocWMHints")?;
            let set_wm_hints: unsafe extern "C" fn(*mut Display, c_ulong, *mut WmHints) -> c_int =
                symbol(library, c"XSetWMHints")?;
            let free_x11: unsafe extern "C" fn(*mut c_void) -> c_int = symbol(library, c"XFree")?;
            // Resolve all symbols before opening X11 resources so errors do not leak handles.
            let mut api = Self {
                library,
                display: ptr::null_mut(),
                window: 0,
                delete: 0,
                protocols: 0,
                resize: symbol(library, c"XResizeWindow")?,
                map: symbol(library, c"XMapRaised")?,
                focus: symbol(library, c"XSetInputFocus")?,
                flush: symbol(library, c"XFlush")?,
                sync: symbol(library, c"XSync")?,
                pending: symbol(library, c"XPending")?,
                next: symbol(library, c"XNextEvent")?,
                lookup: symbol(library, c"XLookupString")?,
                keysym_to_keycode: symbol(library, c"XKeysymToKeycode")?,
                grab_key: symbol(library, c"XGrabKey")?,
                ungrab_key: symbol(library, c"XUngrabKey")?,
                destroy: symbol(library, c"XDestroyWindow")?,
                close: symbol(library, c"XCloseDisplay")?,
            };
            api.display = open(ptr::null());
            if api.display.is_null() {
                std::mem::forget(api);
                return Err("The VST3 editor requires DISPLAY (X11/XWayland)".into());
            }
            detectable(api.display, 1, ptr::null_mut());
            api.window = create(
                api.display,
                root(api.display),
                80,
                80,
                width,
                height,
                0,
                0,
                EDITOR_BACKGROUND_PIXEL,
            );
            select(api.display, api.window, (1 << 17) | (1 << 21) | 1 | 2);
            // A passive grab on the host window receives Space even when focus is
            // inside the child editor window the plugin creates for IPlugView.
            let space = (api.keysym_to_keycode)(api.display, 0x20);
            if space != 0 {
                (api.grab_key)(api.display, i32::from(space), 1 << 15, api.window, 0, 1, 1);
            }
            name(api.display, api.window, title.as_ptr());
            let net_wm_name = atom(api.display, c"_NET_WM_NAME".as_ptr(), 0);
            let net_wm_icon_name = atom(api.display, c"_NET_WM_ICON_NAME".as_ptr(), 0);
            let utf8_string = atom(api.display, c"UTF8_STRING".as_ptr(), 0);
            let bytes = title.as_bytes();
            let byte_len = bytes.len() as c_int;
            for prop in [net_wm_name, net_wm_icon_name] {
                if prop != 0 && utf8_string != 0 {
                    change_property(
                        api.display,
                        api.window,
                        prop,
                        utf8_string,
                        8,
                        0,
                        bytes.as_ptr(),
                        byte_len,
                    );
                }
            }
            api.delete = atom(api.display, c"WM_DELETE_WINDOW".as_ptr(), 0);
            api.protocols = atom(api.display, c"WM_PROTOCOLS".as_ptr(), 0);
            protocols(api.display, api.window, &mut api.delete, 1);
            // Tell X11/XWayland WMs the host container actively accepts focus even
            // when embedded Wine/yabridge children advertise InputHint = False.
            let hints = alloc_wm_hints();
            if !hints.is_null() {
                (*hints).flags = 1 | 2;
                (*hints).input = 1;
                (*hints).initial_state = 1;
                set_wm_hints(api.display, api.window, hints);
                free_x11(hints.cast());
            }
            Ok(api)
        }
    }
    pub fn close_window(&self) {
        unsafe {
            (self.destroy)(self.display, self.window);
            (self.flush)(self.display);
        }
    }

    pub fn grab_midi_keys(&self, enabled: bool) {
        unsafe {
            for key in elevate::musical::controller::computer_midi_keys() {
                let code = (self.keysym_to_keycode)(self.display, u64::from(key.as_bytes()[0]));
                if code == 0 {
                    continue;
                }
                // Capture musical keys without Ctrl/Alt/Shift; allow Caps Lock and Num Lock.
                for modifiers in [0, 2, 16, 18] {
                    if enabled {
                        (self.grab_key)(
                            self.display,
                            i32::from(code),
                            modifiers,
                            self.window,
                            0,
                            1,
                            1,
                        );
                    } else {
                        (self.ungrab_key)(self.display, i32::from(code), modifiers, self.window);
                    }
                }
            }
            (self.flush)(self.display);
        }
    }
    pub fn poll(&self) -> Option<Event> {
        unsafe {
            if (self.pending)(self.display) == 0 {
                return None;
            }
            let mut event = Event { pad: [0; 24] };
            (self.next)(self.display, &mut event);
            Some(event)
        }
    }
    pub fn key(&self, event: &mut Key) -> (u16, u64) {
        let mut bytes = [0; 16];
        let mut symbol = 0;
        let count =
            unsafe { (self.lookup)(event, bytes.as_mut_ptr(), 16, &mut symbol, ptr::null_mut()) };
        (if count == 1 { bytes[0] as u8 as u16 } else { 0 }, symbol)
    }
    pub fn raise(&self) {
        unsafe {
            (self.map)(self.display, self.window);
            (self.sync)(self.display, 0);
        }
    }
    pub fn focus(&self) {
        // Wait for MapNotify: the window manager may defer XMapRaised, and
        // calling XSetInputFocus on a not-yet-visible window triggers BadMatch.
        unsafe {
            (self.focus)(self.display, self.window, 2, 0);
            (self.flush)(self.display);
        }
    }
    pub fn resize(&self, width: u32, height: u32) {
        unsafe {
            (self.resize)(self.display, self.window, width, height);
            (self.flush)(self.display);
        }
    }
}
impl Drop for X11 {
    fn drop(&mut self) {
        unsafe {
            if !self.display.is_null() {
                (self.close)(self.display);
            }
            libc::dlclose(self.library);
        }
    }
}
unsafe fn symbol<T: Copy>(library: *mut c_void, name: &CStr) -> Result<T, String> {
    let pointer = unsafe { libc::dlsym(library, name.as_ptr()) };
    if pointer.is_null() {
        return Err(format!("X11: missing {}", name.to_string_lossy()));
    }
    Ok(unsafe { std::mem::transmute_copy(&pointer) })
}
