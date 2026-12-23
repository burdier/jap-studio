//! Controller and view share only main-thread data. All edits go through
//! the host, never via a pointer to a particular processor instance.
use super::{controller::Controls, *};
use lab440_engine::{
    PARAMS,
    editor::{Editor, HEIGHT, WIDTH},
};
use std::{
    cell::{Cell, RefCell},
    ffi::CStr,
    rc::{Rc, Weak},
};
use vst3::{ComPtr, Steinberg::Linux::*};

pub(super) fn create(controls: Rc<Controls>) -> *mut IPlugView {
    if !Editor::available() {
        return ptr::null_mut();
    }
    let view = View {
        session: Rc::new(Session {
            controls,
            editor: RefCell::default(),
        }),
        size: Cell::new((WIDTH, HEIGHT)),
        frame: RefCell::default(),
        timer: RefCell::default(),
    };
    ComWrapper::new(view)
        .to_com_ptr::<IPlugView>()
        .map_or(ptr::null_mut(), ComPtr::into_raw)
}

struct Session {
    controls: Rc<Controls>,
    editor: RefCell<Option<Editor>>,
}
impl Session {
    fn tick(&self) {
        let before = self.controls.patch.get();
        let Some(after) = self
            .editor
            .borrow_mut()
            .as_mut()
            .and_then(|e| e.poll(before))
        else {
            return;
        };
        let Some(handler) = self.controls.handler.borrow().clone() else {
            return;
        };
        // The program is always first. Selecting it resets every knob in
        // the processor. Also send any custom differences from that factory patch.
        let mut base = before;
        if before.get(0) != after.get(0) {
            base.set(0, after.get(0));
        }
        self.controls.patch.set(after);
        for p in PARAMS {
            let v = after.get(p.id);
            if v == before.get(p.id) && v == base.get(p.id) {
                continue;
            }
            unsafe {
                if handler.beginEdit(p.id) == kResultOk {
                    handler.performEdit(p.id, v);
                    handler.endEdit(p.id);
                }
            }
        }
        if before.get(0) != after.get(0) {
            unsafe { handler.restartComponent(RestartFlags_::kParamValuesChanged) };
        }
    }
}

// The host can retain a timer during teardown. It must not own the view
// through the timer or dispatch edits after the editor has been detached.
struct Timer(Weak<Session>);
impl Class for Timer {
    type Interfaces = (ITimerHandler,);
}
impl ITimerHandlerTrait for Timer {
    unsafe fn onTimer(&self) {
        if let Some(session) = self.0.upgrade() {
            session.tick();
        }
    }
}

struct View {
    session: Rc<Session>,
    size: Cell<(u32, u32)>,
    frame: RefCell<Option<ComPtr<IPlugFrame>>>,
    timer: RefCell<Option<(ComPtr<IRunLoop>, ComPtr<ITimerHandler>)>>,
}
impl Class for View {
    type Interfaces = (IPlugView,);
}
impl View {
    fn stop(&self) {
        let timer = self.timer.take();
        if let Some((run_loop, timer)) = timer {
            unsafe { run_loop.unregisterTimer(timer.as_ptr()) };
        }
        self.session.editor.take();
    }
}
impl Drop for View {
    fn drop(&mut self) {
        self.stop()
    }
}

impl IPlugViewTrait for View {
    unsafe fn isPlatformTypeSupported(&self, platform: FIDString) -> tresult {
        if !platform.is_null() && unsafe { CStr::from_ptr(platform) } == c"X11EmbedWindowID" {
            kResultOk
        } else {
            kResultFalse
        }
    }
    unsafe fn attached(&self, parent: *mut c_void, platform: FIDString) -> tresult {
        if parent.is_null()
            || unsafe { self.isPlatformTypeSupported(platform) } != kResultOk
            || self.session.editor.borrow().is_some()
        {
            return kResultFalse;
        }
        let controls = &self.session.controls;
        let Some(run_loop) = self
            .frame
            .borrow()
            .as_ref()
            .and_then(|f| f.cast::<IRunLoop>())
            .or_else(|| controls.run_loop.borrow().clone())
            .or_else(|| controls.handler.borrow().as_ref().and_then(|h| h.cast()))
        else {
            return kResultFalse;
        };
        let Some(timer) =
            ComWrapper::new(Timer(Rc::downgrade(&self.session))).to_com_ptr::<ITimerHandler>()
        else {
            return kResultFalse;
        };
        let (w, h) = self.size.get();
        let Some(mut editor) = Editor::open(parent as u64, w, h, controls.patch.get()) else {
            return kResultFalse;
        };
        if unsafe { run_loop.registerTimer(timer.as_ptr(), 16) } != kResultOk {
            return kResultFalse;
        }
        self.timer.replace(Some((run_loop, timer)));
        editor.show(true);
        self.session.editor.replace(Some(editor));
        kResultOk
    }
    unsafe fn removed(&self) -> tresult {
        self.session.tick();
        self.stop();
        kResultOk
    }
    unsafe fn setFrame(&self, frame: *mut IPlugFrame) -> tresult {
        self.frame
            .replace(unsafe { ComRef::from_raw(frame) }.map(|f| f.to_com_ptr()));
        kResultOk
    }
    unsafe fn getSize(&self, size: *mut ViewRect) -> tresult {
        let Some(rect) = (unsafe { size.as_mut() }) else {
            return kInvalidArgument;
        };
        let (w, h) = self.size.get();
        *rect = ViewRect {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        };
        kResultOk
    }
    unsafe fn checkSizeConstraint(&self, rect: *mut ViewRect) -> tresult {
        let Some(r) = (unsafe { rect.as_mut() }) else {
            return kInvalidArgument;
        };
        let w = r.right.saturating_sub(r.left).clamp(640, 4096);
        let h = r.bottom.saturating_sub(r.top).clamp(320, 2400);
        r.right = r.left.saturating_add(w);
        r.bottom = r.top.saturating_add(h);
        kResultOk
    }
    unsafe fn onSize(&self, rect: *mut ViewRect) -> tresult {
        let Some(r) = (unsafe { rect.as_ref() }) else {
            return kInvalidArgument;
        };
        let w = r.right.saturating_sub(r.left);
        let h = r.bottom.saturating_sub(r.top);
        if !(1..=4096).contains(&w) || !(1..=2400).contains(&h) {
            return kInvalidArgument;
        }
        self.size.set((w as u32, h as u32));
        if let Some(editor) = self.session.editor.borrow_mut().as_mut() {
            editor.resize(w as u32, h as u32);
        }
        kResultOk
    }
    unsafe fn canResize(&self) -> tresult {
        kResultOk
    }
    unsafe fn onFocus(&self, _: TBool) -> tresult {
        kResultFalse
    }
    unsafe fn onWheel(&self, _: f32) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyDown(&self, _: char16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
    unsafe fn onKeyUp(&self, _: char16, _: i16, _: i16) -> tresult {
        kResultFalse
    }
}
