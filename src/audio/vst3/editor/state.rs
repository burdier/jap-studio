//! Captures state on the plugin's owning thread. The worker opens an independent instance.
use super::super::VstEngine;
use super::{
    EditorHandle,
    session::{Session, spawn},
    stream::Stream,
};
use elevate::musical::fx::VstPreset;
use std::{
    path::PathBuf,
    sync::{atomic::Ordering, mpsc},
};
use vst3::{
    ComPtr, ComWrapper,
    Steinberg::{Vst::*, *},
};

pub(crate) type PendingState = mpsc::Receiver<Result<PluginState, String>>;
pub(crate) struct PluginState {
    path: PathBuf,
    class: String,
    instrument: bool,
    component: Option<Vec<u8>>,
    controller: Option<Vec<u8>>,
    pending: Vec<(ParamID, f64)>,
}
impl PluginState {
    pub fn project_preset(self) -> Result<VstPreset, String> {
        let mut bytes = b"JVS1".to_vec();
        for chunk in [self.component, self.controller] {
            let length = chunk.as_ref().map_or(u32::MAX, |c| c.len() as u32);
            bytes.extend_from_slice(&length.to_le_bytes());
            if let Some(chunk) = chunk {
                bytes.extend_from_slice(&chunk);
            }
        }
        for (id, value) in self.pending {
            if !(0.0..=1.).contains(&value) {
                return Err("VST3 parameter out of range".into());
            }
            bytes.extend_from_slice(&id.to_le_bytes());
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        VstPreset::new(bytes)
    }

    pub fn from_effect_preset(
        path: PathBuf,
        class: String,
        preset: &VstPreset,
    ) -> Result<Self, String> {
        Self::from_preset(path, class, false, preset)
    }

    pub fn from_instrument_preset(
        path: PathBuf,
        class: String,
        preset: &VstPreset,
    ) -> Result<Self, String> {
        Self::from_preset(path, class, true, preset)
    }

    fn from_preset(
        path: PathBuf,
        class: String,
        instrument: bool,
        preset: &VstPreset,
    ) -> Result<Self, String> {
        let mut data = preset
            .bytes()
            .strip_prefix(b"JVS1")
            .ok_or("Unknown VST3 state version")?;
        let mut chunk = || -> Result<Option<Vec<u8>>, String> {
            let (size, rest) = data.split_at_checked(4).ok_or("Truncated VST3 state")?;
            let size = u32::from_le_bytes(size.try_into().unwrap());
            data = rest;
            if size == u32::MAX {
                return Ok(None);
            }
            let (bytes, rest) = data
                .split_at_checked(size as usize)
                .ok_or("Truncated VST3 chunk")?;
            data = rest;
            Ok(Some(bytes.to_vec()))
        };
        let component = chunk()?;
        let controller = chunk()?;
        if data.len() % 12 != 0 || data.len() / 12 > 16384 {
            return Err("Invalid VST3 parameter list".into());
        }
        let mut pending = Vec::new();
        for entry in data.chunks_exact(12) {
            let id = u32::from_le_bytes(entry[..4].try_into().unwrap());
            let value = f64::from_le_bytes(entry[4..].try_into().unwrap());
            if !(0.0..=1.).contains(&value) {
                return Err("VST3 parameter out of range".into());
            }
            pending.push((id, value));
        }
        Ok(Self {
            path,
            class,
            instrument,
            component,
            controller,
            pending,
        })
    }
    pub fn instantiate(self, rate: u32) -> Result<VstEngine, String> {
        let path = self.path.clone();
        let class = self.class.clone();
        let instrument = self.instrument;
        spawn(&path, rate, Some(class), instrument, Some(self))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}
fn read_state(
    get: impl FnOnce(*mut IBStream) -> tresult,
    optional: bool,
) -> Result<Option<Vec<u8>>, String> {
    let stream = ComWrapper::new(Stream::default());
    let interface = stream.to_com_ptr::<IBStream>().unwrap();
    let result = get(interface.as_ptr());
    if result == kResultOk {
        return Ok(Some(stream.take_bytes()));
    }
    if result == kNotImplemented || (optional && result == kResultFalse) {
        return Ok(None);
    }
    Err(format!("getState returned {result}"))
}
fn apply_state(
    bytes: Vec<u8>,
    apply: impl FnOnce(*mut IBStream) -> tresult,
    label: &str,
    optional: bool,
) -> Result<(), String> {
    let stream = ComWrapper::new(Stream::from_bytes(bytes))
        .to_com_ptr::<IBStream>()
        .unwrap();
    let result = apply(stream.as_ptr());
    if result == kResultOk || (optional && (result == kNotImplemented || result == kResultFalse)) {
        Ok(())
    } else {
        Err(format!("{label} returned {result}"))
    }
}
impl Session {
    pub(super) fn capture(&self) -> Result<PluginState, String> {
        let applied = self.handler.applied.load(Ordering::Acquire);
        let component = read_state(|s| unsafe { self.component.getState(s) }, false)?;
        let controller = self
            .controller
            .as_ref()
            .map(|c| read_state(|s| unsafe { c.getState(s) }, true))
            .transpose()?
            .flatten()
            .filter(|ctrl| self.separate_controller || Some(ctrl) != component.as_ref());
        let mut pending = self.handler.pending(applied)?;
        if component.as_ref().is_none_or(Vec::is_empty)
            && let Some(c) = &self.controller
        {
            // Some plugins only expose normalized parameters and write an empty chunk.
            let mut parameters = Vec::new();
            let count = unsafe { c.getParameterCount() };
            if !(0..=16384).contains(&count) {
                return Err("Parameter count out of range".into());
            }
            let skip = (ParameterInfo_::ParameterFlags_::kIsReadOnly
                | ParameterInfo_::ParameterFlags_::kIsHidden
                | ParameterInfo_::ParameterFlags_::kIsProgramChange) as i32;
            for index in 0..count {
                let mut info: ParameterInfo = unsafe { std::mem::zeroed() };
                if unsafe { c.getParameterInfo(index, &mut info) } != kResultOk {
                    return Err("Could not read a VST3 parameter".into());
                }
                if info.flags & skip == 0 && !self.is_midi_mapped(info.id) {
                    parameters.push((info.id, unsafe { c.getParamNormalized(info.id) }));
                }
            }
            for (id, value) in pending.drain(..) {
                if let Some(p) = parameters.iter_mut().find(|(i, _)| *i == id) {
                    p.1 = value
                } else {
                    parameters.push((id, value));
                }
            }
            pending = parameters;
        }
        Ok(PluginState {
            path: self.path.clone(),
            class: self.class_id.clone(),
            instrument: self.instrument,
            component,
            controller,
            pending,
        })
    }
    pub(crate) fn restore(&mut self, state: PluginState) -> Result<(), String> {
        // Reset the stream for each reader. Per VST3 spec, pass component state to
        // controller.setComponentState() even for single-component plugins (kNotImplemented is OK).
        let for_controller = state.component.clone();
        if let Some(bytes) = state.component.filter(|v| !v.is_empty()) {
            apply_state(
                bytes,
                |s| unsafe { self.component.setState(s) },
                "component.setState",
                false,
            )?;
        }
        if let Some(controller) = &self.controller {
            if let Some(bytes) = for_controller.filter(|v| !v.is_empty()) {
                apply_state(
                    bytes,
                    |s| unsafe { controller.setComponentState(s) },
                    "setComponentState",
                    true,
                )?;
            }
            if let Some(bytes) = state.controller.filter(|v| !v.is_empty()) {
                apply_state(
                    bytes,
                    |s| unsafe { controller.setState(s) },
                    "controller.setState",
                    !self.separate_controller,
                )?;
            }
        }
        if let Some(controller) = &self.controller {
            for &(id, value) in &state.pending {
                unsafe {
                    controller.setParamNormalized(id, value);
                }
            }
        }
        self.initial_parameters = state.pending;
        Ok(())
    }
    pub(super) fn is_midi_mapped(&self, id: ParamID) -> bool {
        self.mapping.iter().any(|ch| ch.contains(&Some(id)))
    }
    pub(super) fn refresh_project_preset(
        &self,
        handle: &EditorHandle,
    ) -> Result<VstPreset, String> {
        let result = self.capture().and_then(|s| s.project_preset());
        if let Ok(mut slot) = handle.project_preset.lock() {
            match (&*slot, &result) {
                (Some(Ok(existing)), Ok(next)) if existing == next => {}
                _ => *slot = Some(result.clone()),
            }
        }
        result
    }
    pub(super) fn sync_parameters(&self) {
        let Some(controller) = &self.controller else {
            return;
        };
        // Never push hidden, read-only, program-change, or IMidiMapping CC parameters back into
        // DSP: frameworks like DPF expose 2,080+ hidden MIDI CC & Program Change parameters whose
        // getParamNormalized() is 0.0, which would blast CC 7=0 / CC 121 / Program 0 into DSP.
        let skip = (ParameterInfo_::ParameterFlags_::kIsReadOnly
            | ParameterInfo_::ParameterFlags_::kIsHidden
            | ParameterInfo_::ParameterFlags_::kIsProgramChange) as i32;
        unsafe {
            for index in 0..controller.getParameterCount().clamp(0, 16384) {
                let mut info: ParameterInfo = std::mem::zeroed();
                if controller.getParameterInfo(index, &mut info) != kResultOk {
                    continue;
                }
                if info.flags & skip != 0 || self.is_midi_mapped(info.id) {
                    continue;
                }
                if !self
                    .handler
                    .push_host_edit(info.id, controller.getParamNormalized(info.id))
                {
                    break;
                }
            }
        }
    }
    pub(super) fn parameter_meta(&self, id: ParamID) -> (String, String) {
        let Some(controller) = &self.controller else {
            return (format!("Param #{id}"), String::new());
        };
        unsafe {
            for index in 0..controller.getParameterCount().clamp(0, 16384) {
                let mut info: ParameterInfo = std::mem::zeroed();
                if controller.getParameterInfo(index, &mut info) == kResultOk && info.id == id {
                    let title = utf16_cstr(&info.title);
                    let units = utf16_cstr(&info.units);
                    return (
                        if title.is_empty() {
                            format!("Param #{id}")
                        } else {
                            title
                        },
                        units,
                    );
                }
            }
        }
        (format!("Param #{id}"), String::new())
    }
}

pub(super) fn utf16_cstr(slice: &[u16]) -> String {
    let end = slice.iter().position(|&v| v == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..end]).trim().to_string()
}

pub(crate) fn sync_state(
    component: &ComPtr<IComponent>,
    controller: &ComPtr<IEditController>,
) -> Result<(), String> {
    let stream = ComWrapper::new(Stream::default())
        .to_com_ptr::<IBStream>()
        .unwrap();
    unsafe {
        if component.getState(stream.as_ptr()) == kResultOk {
            stream.seek(0, 0, std::ptr::null_mut());
            let result = controller.setComponentState(stream.as_ptr());
            if result != kResultOk && result != kNotImplemented {
                return Err(format!("VST3: sync controller ({result})"));
            }
        }
    }
    Ok(())
}
