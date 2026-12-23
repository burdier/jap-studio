//! Reparent only the invisible GPUI window bearing this process's own title.
//! Xlib is linked here, never in the synth or host plugin.
use std::ffi::{CStr, c_char, c_int, c_ulong, c_void};
type Xid = c_ulong;
type Display = *mut c_void;
#[link(name = "X11")]
unsafe extern "C" {
    fn XOpenDisplay(name: *const c_char) -> Display;
    fn XDefaultRootWindow(d: Display) -> Xid;
    fn XQueryTree(
        d: Display,
        w: Xid,
        root: *mut Xid,
        parent: *mut Xid,
        children: *mut *mut Xid,
        count: *mut u32,
    ) -> c_int;
    fn XFetchName(d: Display, w: Xid, name: *mut *mut c_char) -> c_int;
    fn XFree(p: *mut c_void) -> c_int;
    fn XReparentWindow(d: Display, w: Xid, parent: Xid, x: c_int, y: c_int) -> c_int;
    fn XMoveResizeWindow(d: Display, w: Xid, x: c_int, y: c_int, width: u32, height: u32) -> c_int;
    fn XMapWindow(d: Display, w: Xid) -> c_int;
    fn XUnmapWindow(d: Display, w: Xid) -> c_int;
    fn XFlush(d: Display) -> c_int;
    fn XCloseDisplay(d: Display) -> c_int;
}
pub struct Embed {
    d: Display,
    w: Xid,
    last: Option<(bool, u32, u32)>,
}
impl Embed {
    pub fn attach(parent: Xid, title: &str) -> Option<Self> {
        unsafe {
            let d = XOpenDisplay(std::ptr::null());
            if d.is_null() {
                return None;
            }
            let mut view = Self {
                d,
                w: 0,
                last: None,
            };
            let (mut root, mut up, mut children, mut count) = (0, 0, std::ptr::null_mut(), 0);
            if XQueryTree(
                d,
                XDefaultRootWindow(d),
                &mut root,
                &mut up,
                &mut children,
                &mut count,
            ) == 0
                || children.is_null()
            {
                return None;
            }
            for &w in std::slice::from_raw_parts(children, count as usize)
                .iter()
                .rev()
            {
                let mut name = std::ptr::null_mut();
                if XFetchName(d, w, &mut name) != 0 && !name.is_null() {
                    let matches = CStr::from_ptr(name).to_bytes() == title.as_bytes();
                    XFree(name.cast());
                    if matches {
                        view.w = w;
                        break;
                    }
                }
            }
            XFree(children.cast());
            if view.w == 0 {
                return None;
            }
            XReparentWindow(d, view.w, parent, 0, 0);
            XFlush(d);
            Some(view)
        }
    }
    pub fn update(&mut self, bounds: (bool, u32, u32)) {
        if self.last == Some(bounds) {
            return;
        }
        let (visible, w, h) = bounds;
        unsafe {
            XMoveResizeWindow(self.d, self.w, 0, 0, w.max(1), h.max(1));
            if visible {
                XMapWindow(self.d, self.w);
            } else {
                XUnmapWindow(self.d, self.w);
            }
            XFlush(self.d);
        }
        self.last = Some(bounds);
    }
}
impl Drop for Embed {
    fn drop(&mut self) {
        unsafe {
            XCloseDisplay(self.d);
        }
    }
}
