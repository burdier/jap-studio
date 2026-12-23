//! The embedded editor and generic host controls share one patch on the UI thread.
//! MIDI controller parameters are hidden, transient and distinct per MPE channel.
use super::*;
use lab440_engine::{PARAMS, State};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
use vst3::ComPtr;

const CC: &[u8] = &[1, 6, 38, 64, 74, 100, 101, 120, 123, 128, 129];
const MIDI_BASE: u32 = 0x440000;
pub(crate) const MIDI_COUNT: usize = 16 * CC.len();

pub(crate) fn midi_pair(id: u32) -> Option<(u8, u8)> {
    let i = id.checked_sub(MIDI_BASE)? as usize;
    (i < MIDI_COUNT).then(|| ((i / CC.len()) as u8, CC[i % CC.len()]))
}

fn valid(id: u32) -> bool {
    midi_pair(id).is_some() || PARAMS.iter().any(|p| p.id == id)
}

fn steps(id: u32) -> u32 {
    match midi_pair(id) {
        Some((_, 129)) => 16383,
        Some(_) => 127,
        None => PARAMS.iter().find(|p| p.id == id).map_or(0, |p| p.steps),
    }
}

fn default_midi(cc: u8) -> f64 {
    match cc {
        129 => 8192. / 16383.,
        74 => 64. / 127.,
        100 | 101 => 1.,
        _ => 0.,
    }
}

#[derive(Default)]
pub(super) struct Controls {
    pub patch: Cell<State>,
    pub handler: RefCell<Option<ComPtr<IComponentHandler>>>,
    #[cfg(target_os = "linux")]
    pub run_loop: RefCell<Option<ComPtr<Linux::IRunLoop>>>,
}

pub(crate) struct Controller {
    controls: Rc<Controls>,
    midi: [Cell<f64>; MIDI_COUNT],
}

impl Controller {
    pub fn new() -> Self {
        Self {
            controls: Rc::default(),
            midi: std::array::from_fn(|i| Cell::new(default_midi(CC[i % CC.len()]))),
        }
    }
}

impl Class for Controller {
    type Interfaces = (IEditController, IMidiMapping);
}

impl IPluginBaseTrait for Controller {
    unsafe fn initialize(&self, _host: *mut FUnknown) -> tresult {
        #[cfg(target_os = "linux")]
        self.controls
            .run_loop
            .replace(unsafe { ComRef::from_raw(_host) }.and_then(|h| h.cast()));
        kResultOk
    }
    unsafe fn terminate(&self) -> tresult {
        self.controls.handler.replace(None);
        #[cfg(target_os = "linux")]
        self.controls.run_loop.replace(None);
        kResultOk
    }
}

impl IEditControllerTrait for Controller {
    unsafe fn setComponentState(&self, stream: *mut IBStream) -> tresult {
        let Some(state) = (unsafe { state::read_state(stream) }) else {
            return kResultFalse;
        };
        self.controls.patch.set(state);
        kResultOk
    }

    // No editor-only settings. The component owns the authoritative state.
    unsafe fn setState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }
    unsafe fn getState(&self, _: *mut IBStream) -> tresult {
        kNotImplemented
    }

    unsafe fn getParameterCount(&self) -> i32 {
        (PARAMS.len() + MIDI_COUNT) as i32
    }

    unsafe fn getParameterInfo(&self, index: i32, out: *mut ParameterInfo) -> tresult {
        if out.is_null() || index < 0 {
            return kInvalidArgument;
        }
        let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
        let i = index as usize;
        if let Some(p) = PARAMS.get(i) {
            info.id = p.id;
            wide(&mut info.title, p.name);
            wide(&mut info.shortTitle, p.name);
            info.defaultNormalizedValue = p.default_value();
            info.stepCount = p.steps as i32;
            info.flags = ParameterInfo_::ParameterFlags_::kCanAutomate;
            if p.id == 0 {
                info.flags |= ParameterInfo_::ParameterFlags_::kIsList;
            }
        } else {
            if i >= PARAMS.len() + MIDI_COUNT {
                return kInvalidArgument;
            }
            let id = MIDI_BASE + (i - PARAMS.len()) as u32;
            let Some((channel, cc)) = midi_pair(id) else {
                return kInvalidArgument;
            };
            info.id = id;
            let title = format!("MIDI {} · {}", channel + 1, cc);
            wide(&mut info.title, &title);
            wide(&mut info.shortTitle, &title);
            info.flags = ParameterInfo_::ParameterFlags_::kIsHidden;
            info.defaultNormalizedValue = default_midi(cc);
            info.stepCount = steps(id) as i32;
        }
        unsafe { out.write(info) };
        kResultOk
    }

    unsafe fn getParamStringByValue(&self, id: u32, value: f64, out: *mut String128) -> tresult {
        let Some(out) = (unsafe { out.as_mut() }) else {
            return kInvalidArgument;
        };
        if !valid(id) || !value.is_finite() {
            return kInvalidArgument;
        }
        let value = value.clamp(0., 1.);
        if let Some(p) = PARAMS.iter().find(|p| p.id == id && p.steps > 0) {
            let step = (value * f64::from(p.steps)).round() as u32;
            if let Some(label) = p.step_label(step) {
                wide(out, label)
            } else {
                wide(out, &(step + p.step_offset()).to_string())
            }
        } else if steps(id) > 0 {
            wide(out, &format!("{:.0}", value * steps(id) as f64));
        } else {
            wide(out, &format!("{:.2}%", value * 100.));
        }
        kResultOk
    }

    unsafe fn getParamValueByString(&self, id: u32, input: *mut TChar, out: *mut f64) -> tresult {
        if !valid(id) || input.is_null() || out.is_null() {
            return kInvalidArgument;
        }
        let mut len = 0;
        while len < 128 && unsafe { *input.add(len) } != 0 {
            len += 1;
        }
        let Ok(s) =
            String::from_utf16(unsafe { std::slice::from_raw_parts(input.cast::<u16>(), len) })
        else {
            return kInvalidArgument;
        };
        let value = if let Some(p) = PARAMS.iter().find(|p| p.id == id && p.steps > 0) {
            let Some(step) = p.parse_step(&s) else {
                return kInvalidArgument;
            };
            f64::from(step) / f64::from(p.steps)
        } else {
            let Ok(x) = s.trim().trim_end_matches('%').parse::<f64>() else {
                return kInvalidArgument;
            };
            unsafe { self.plainParamToNormalized(id, x) }
        };
        if !value.is_finite() {
            return kInvalidArgument;
        }
        unsafe { out.write(value) };
        kResultOk
    }

    unsafe fn normalizedParamToPlain(&self, id: u32, value: f64) -> f64 {
        if steps(id) == 0 {
            value * 100.
        } else {
            (value * steps(id) as f64).round()
        }
    }

    unsafe fn plainParamToNormalized(&self, id: u32, value: f64) -> f64 {
        let scale = if steps(id) == 0 {
            100.
        } else {
            steps(id) as f64
        };
        (value / scale).clamp(0., 1.)
    }

    unsafe fn getParamNormalized(&self, id: u32) -> f64 {
        if midi_pair(id).is_some() {
            return self.midi[(id - MIDI_BASE) as usize].get();
        }
        if !valid(id) {
            return 0.;
        }
        self.controls.patch.get().get(id)
    }

    unsafe fn setParamNormalized(&self, id: u32, value: f64) -> tresult {
        if !valid(id) || !value.is_finite() {
            return kInvalidArgument;
        }
        let value = value.clamp(0., 1.);
        if midi_pair(id).is_some() {
            self.midi[(id - MIDI_BASE) as usize].set(value);
            return kResultOk;
        }
        let mut patch = self.controls.patch.get();
        let old = patch.get(id);
        patch.set(id, value);
        self.controls.patch.set(patch);
        if id == 0 && old != patch.get(id) {
            let handler = self.controls.handler.borrow().clone();
            if let Some(handler) = handler {
                unsafe { handler.restartComponent(RestartFlags_::kParamValuesChanged) };
            }
        }
        kResultOk
    }

    unsafe fn setComponentHandler(&self, handler: *mut IComponentHandler) -> tresult {
        self.controls
            .handler
            .replace(unsafe { ComRef::from_raw(handler) }.map(|h| h.to_com_ptr()));
        kResultOk
    }

    unsafe fn createView(&self, _name: *const c_char) -> *mut IPlugView {
        #[cfg(target_os = "linux")]
        if !_name.is_null() && unsafe { std::ffi::CStr::from_ptr(_name) } == c"editor" {
            return super::view::create(self.controls.clone());
        }
        ptr::null_mut()
    }
}

impl IMidiMappingTrait for Controller {
    unsafe fn getMidiControllerAssignment(
        &self,
        bus: i32,
        channel: i16,
        cc: CtrlNumber,
        id: *mut ParamID,
    ) -> tresult {
        if bus != 0 || !(0..16).contains(&channel) || id.is_null() {
            return kResultFalse;
        }
        let Some(index) = CC.iter().position(|&x| i16::from(x) == cc) else {
            return kResultFalse;
        };
        unsafe { id.write(MIDI_BASE + (channel as usize * CC.len() + index) as u32) };
        kResultOk
    }
}
