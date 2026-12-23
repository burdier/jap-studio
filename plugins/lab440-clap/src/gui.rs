//! One embedded editor per CLAP instance. Creation is deferred until show()
//! so querying sizes or scanning plugins never starts an editor process.
use super::{Instance, abi::Plugin, gui_abi::*, timer::Timer};
use lab440_engine::editor::{Editor, HEIGHT, WIDTH};
use std::ffi::{CStr, c_char};

pub(super) static GUI: Gui = Gui {
    supported,
    preferred,
    create,
    destroy,
    set_scale,
    get_size,
    can_resize,
    resize_hints,
    adjust_size,
    set_size,
    set_parent,
    set_transient,
    suggest_title,
    show,
    hide,
};
pub(super) static TIMERS: Timers = Timers { on_timer };

#[derive(Default)]
pub(super) struct Session {
    created: bool,
    parent: std::ffi::c_ulong,
    size: (u32, u32),
    editor: Option<Editor>,
    timer: Option<Timer>,
}

fn tick(instance: &Instance) {
    let before = instance.main_state();
    let edit = instance
        .gui
        .borrow_mut()
        .editor
        .as_mut()
        .and_then(|e| e.poll(before));
    if let Some(state) = edit {
        instance.edit(state);
    }
}

pub(super) fn wake(instance: &Instance) {
    if matches!(instance.gui.borrow().timer, Some(Timer::Wake { .. })) {
        tick(instance);
    }
}

extern "C" fn on_timer(plugin: &Plugin, timer_id: u32) {
    let instance = plugin.instance();
    if matches!(instance.gui.borrow().timer, Some(Timer::Native { id, .. }) if timer_id == id) {
        tick(instance);
    }
}

unsafe extern "C" fn supported(_: &Plugin, api: *const c_char, floating: bool) -> bool {
    !floating && !api.is_null() && unsafe { CStr::from_ptr(api) } == c"x11"
}

unsafe extern "C" fn preferred(_: &Plugin, api: *mut *const c_char, floating: *mut bool) -> bool {
    if api.is_null() || floating.is_null() {
        return false;
    }
    unsafe {
        api.write(c"x11".as_ptr());
        floating.write(false);
    }
    true
}

unsafe extern "C" fn create(plugin: &Plugin, api: *const c_char, floating: bool) -> bool {
    if !unsafe { supported(plugin, api, floating) } {
        return false;
    }
    let mut gui = plugin.instance().gui.borrow_mut();
    if gui.created {
        return false;
    }
    gui.created = true;
    gui.size = (WIDTH, HEIGHT);
    true
}

pub(super) extern "C" fn destroy(plugin: &Plugin) {
    let instance = plugin.instance();
    if !instance.gui.borrow().created {
        return;
    }
    hide(plugin);
    instance.gui.take();
}

extern "C" fn set_scale(_: &Plugin, _: f64) -> bool {
    false
}

unsafe extern "C" fn get_size(plugin: &Plugin, w: *mut u32, h: *mut u32) -> bool {
    let gui = plugin.instance().gui.borrow();
    if !gui.created || w.is_null() || h.is_null() {
        return false;
    }
    unsafe {
        w.write(gui.size.0);
        h.write(gui.size.1);
    }
    true
}

extern "C" fn can_resize(_: &Plugin) -> bool {
    true
}
unsafe extern "C" fn resize_hints(_: &Plugin, out: *mut ResizeHints) -> bool {
    if out.is_null() {
        return false;
    }
    unsafe {
        out.write(ResizeHints {
            horizontal: true,
            vertical: true,
            preserve_aspect_ratio: false,
            aspect_ratio_width: 0,
            aspect_ratio_height: 0,
        })
    };
    true
}
unsafe extern "C" fn adjust_size(_: &Plugin, w: *mut u32, h: *mut u32) -> bool {
    if w.is_null() || h.is_null() {
        return false;
    }
    unsafe {
        *w = (*w).clamp(640, 4096);
        *h = (*h).clamp(320, 2400);
    }
    true
}
extern "C" fn set_size(plugin: &Plugin, w: u32, h: u32) -> bool {
    let mut gui = plugin.instance().gui.borrow_mut();
    if !gui.created || !(1..=4096).contains(&w) || !(1..=2400).contains(&h) {
        return false;
    }
    gui.size = (w, h);
    if let Some(editor) = &mut gui.editor {
        editor.resize(w, h);
    }
    true
}
unsafe extern "C" fn set_parent(plugin: &Plugin, parent: *const Window) -> bool {
    let Some(window) = (unsafe { parent.as_ref() }) else {
        return false;
    };
    if !unsafe { supported(plugin, window.api, false) } || window.x11 == 0 {
        return false;
    }
    let mut gui = plugin.instance().gui.borrow_mut();
    if !gui.created || (gui.editor.is_some() && gui.parent != window.x11) {
        return false;
    }
    gui.parent = window.x11;
    true
}
extern "C" fn set_transient(_: &Plugin, _: *const Window) -> bool {
    false
}
extern "C" fn suggest_title(_: &Plugin, _: *const c_char) {}

#[allow(clippy::unnecessary_cast)] // X11 IDs are unsigned long on both ILP32 and LP64.
extern "C" fn show(plugin: &Plugin) -> bool {
    let instance = plugin.instance();
    {
        let mut gui = instance.gui.borrow_mut();
        if !gui.created || gui.parent == 0 {
            return false;
        }
        if gui.timer.is_some() {
            return true;
        }
        if gui.editor.is_none() {
            let (w, h) = gui.size;
            gui.editor = Editor::open(gui.parent as u64, w, h, instance.main_state());
            if gui.editor.is_none() {
                return false;
            }
        }
    }
    let Some(timer) = Timer::start(unsafe { &*instance.host }) else {
        instance.gui.borrow_mut().editor.take();
        return false;
    };
    let mut gui = instance.gui.borrow_mut();
    gui.timer = Some(timer);
    if let Some(editor) = &mut gui.editor {
        editor.show(true);
    }
    true
}
extern "C" fn hide(plugin: &Plugin) -> bool {
    let instance = plugin.instance();
    let timer = instance.gui.borrow_mut().timer.take();
    if let Some(timer) = timer {
        timer.stop();
        tick(instance);
    }
    let mut gui = instance.gui.borrow_mut();
    if let Some(editor) = &mut gui.editor {
        editor.show(false);
    }
    gui.created
}
