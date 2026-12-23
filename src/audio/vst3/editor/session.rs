//! One owning thread for lifecycle/editor. The audio callback owns only the RT processor.
use super::super::{
    VstEngine, buffers::Buffers, events::Events, module::Module, parameters::Changes,
};
use super::{Command, EditorHandle, Handler, window::Window};
use std::{
    path::Path,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use vst3::{
    ComPtr, ComWrapper,
    Steinberg::{Vst::*, *},
};

pub(crate) struct Session {
    pub initial_parameters: Vec<(ParamID, f64)>,
    pub path: std::path::PathBuf,
    pub class_id: String,
    pub component: ComPtr<IComponent>,
    pub processor: ComPtr<IAudioProcessor>,
    pub controller: Option<ComPtr<IEditController>>,
    pub separate_controller: bool,
    pub initialized: bool,
    pub active: bool,
    pub processing: bool,
    pub name: String,
    pub instrument: bool,
    pub rate: f64,
    pub buffers: Buffers,
    pub mapping: [[Option<u32>; 130]; 16],
    pub host: ComPtr<IHostApplication>,
    pub handler: ComWrapper<Handler>,
    pub _module: Module,
}
pub(crate) fn spawn(
    bundle: &Path,
    sample_rate: u32,
    class: Option<String>,
    instrument: bool,
    state: Option<super::PluginState>,
) -> Result<VstEngine, String> {
    let path = bundle.to_owned();
    let (ready, receive) = mpsc::sync_channel(1);
    let (commands, incoming) = mpsc::sync_channel(64);
    let handle = EditorHandle {
        project_preset: Default::default(),
        last_touched: Default::default(),
        latency: Default::default(),
        commands,
        visible: Default::default(),
        closed: Arc::new(AtomicBool::new(false)),
        message: Arc::new(Mutex::new(None)),
        transport_toggles: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        midi_enabled: Arc::new(AtomicBool::new(false)),
        midi_keys: Arc::new(Mutex::new(std::collections::VecDeque::with_capacity(128))),
        join: Arc::new(Mutex::new(None)),
    };
    let owner = handle.clone();
    let join = std::thread::Builder::new()
        .name("vst3-editor".into())
        .spawn(move || {
            let (producer, consumer) = rtrb::RingBuffer::new(4096);
            let mut session = match Session::load(
                &path,
                sample_rate,
                producer,
                class.as_deref(),
                instrument,
                state,
            ) {
                Ok(session) => session,
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return;
                }
            };
            let restore_parameters = !session.initial_parameters.is_empty();
            let events = ComWrapper::new(Events::new());
            // Large synths (e.g. Vital) expose ~800+ parameters synced on preset switches.
            let change_cap = 4096.max(256 + session.initial_parameters.len());
            let changes = ComWrapper::new(Changes::new(change_cap));
            for (id, value) in session.initial_parameters.drain(..) {
                changes.set(id, value);
            }
            let feedback = ComWrapper::new(Changes::new(1024));
            let (to_controller, feedback_rx) = rtrb::RingBuffer::new(4096);
            let mut engine = VstEngine {
                export_latency: None,
                feedback_interface: feedback.to_com_ptr().unwrap(),
                feedback,
                to_controller,
                processor: Some(session.processor.clone()),
                editor: handle.clone(),
                edits: consumer,
                applied_edit: session.handler.applied.clone(),
                events_interface: events.to_com_ptr().unwrap(),
                events,
                changes_interface: changes.to_com_ptr().unwrap(),
                changes,
                mapping: session.mapping,
                mpe_pitch: session.instrument
                    && super::super::note_pitch::supports_mpe_pitch(&session.mapping),
                mpe_voices: [None; 15],
                held: [[false; 128]; 16],
                live_keys: [0; 16],
                live_pedals: 0,
                name: session.name.clone(),
                class_id: session.class_id.clone(),
                failed: false,
                rate: sample_rate as f64,
                frame: 0,
                buffers: std::mem::replace(&mut session.buffers, Buffers::empty()),
            };
            // Parameter-based presets reach the DSP via process. Render a silent frame
            // and reset its buffers before handing over the instance.
            let latency = if restore_parameters {
                if session.instrument {
                    engine.render(&mut [0.], &mut [0.]);
                } else {
                    engine.process_effect(&mut [[0., 0.]]);
                }
                engine.frame = 0;
                if engine.failed {
                    Err(format!(
                        "{}: failed to restore VST3 parameters",
                        session.name
                    ))
                } else {
                    session.reactivate_latency()
                }
            } else {
                Ok(unsafe { session.processor.getLatencySamples() })
            };
            match latency {
                Ok(samples) => handle.latency.set_initial(samples),
                Err(error) => {
                    let _ = ready.send(Err(error));
                    return;
                }
            }
            // Notifications emitted during initialization/restore (latency, param value refresh)
            // are already accounted for in the restored component and initial latency read.
            session.handler.restart.fetch_and(
                !(RestartFlags_::kLatencyChanged | RestartFlags_::kParamValuesChanged),
                Ordering::AcqRel,
            );
            let _ = session.handler.take_resync_overflow();
            if ready.send(Ok(engine)).is_err() {
                return;
            }
            session.run(incoming, &handle, feedback_rx);
        })
        .map_err(|e| e.to_string())?;
    *owner.join.lock().map_err(|e| e.to_string())? = Some(join);
    receive
        .recv()
        .map_err(|e| format!("VST3 thread terminated during load: {e}"))?
}
impl Session {
    fn run(
        &mut self,
        incoming: mpsc::Receiver<Command>,
        handle: &EditorHandle,
        mut feedback: rtrb::Consumer<(u32, f64)>,
    ) {
        let mut preset_revision = None;
        let mut preset_dirty = self.handler.dirty_seq();
        let mut last_state_poll = Instant::now();
        let mut last_touch_seq = 0u64;
        let mut watched: Option<(ParamID, Arc<AtomicU64>)> = None;
        let mut window: Option<Window> = None;
        while !handle.closed.load(Ordering::Acquire) {
            match incoming.recv_timeout(Duration::from_millis(8)) {
                Ok(Command::WatchParameter(title, reply)) => {
                    let id = self.controller.as_ref().and_then(|c| unsafe {
                        (0..c.getParameterCount().clamp(0, 16384)).find_map(|index| {
                            let mut info: ParameterInfo = std::mem::zeroed();
                            if c.getParameterInfo(index, &mut info) != kResultOk {
                                return None;
                            }
                            let end = info
                                .title
                                .iter()
                                .position(|&v| v == 0)
                                .unwrap_or(info.title.len());
                            info.title[..end]
                                .iter()
                                .copied()
                                .eq(title.encode_utf16())
                                .then_some(info.id)
                        })
                    });
                    let result = id
                        .map(|id| {
                            let value = Arc::new(AtomicU64::new(0));
                            watched = Some((id, value.clone()));
                            value
                        })
                        .ok_or_else(|| format!("VST3 does not publish {title}"));
                    let _ = reply.send(result);
                }
                Ok(Command::WatchState(saved, reply)) => {
                    let rev = self.handler.revision();
                    let dirty = self.handler.dirty_seq();
                    let result = saved
                        .map(Ok)
                        .unwrap_or_else(|| self.capture().and_then(|s| s.project_preset()));
                    let status = result.as_ref().map(|_| ()).map_err(Clone::clone);
                    *handle.project_preset.lock().unwrap() = Some(result);
                    preset_revision = Some(rev);
                    preset_dirty = dirty;
                    last_state_poll = Instant::now();
                    let _ = reply.send(status);
                }
                Ok(Command::RefreshState(reply)) => {
                    let result = self.refresh_project_preset(handle);
                    if preset_revision.is_some() {
                        preset_revision = Some(self.handler.revision());
                        preset_dirty = self.handler.dirty_seq();
                        last_state_poll = Instant::now();
                    }
                    let _ = reply.send(result);
                }
                Ok(Command::Capture(reply)) => {
                    let _ = reply.send(self.capture().map_err(|e| format!("{}: {e}", self.name)));
                }
                Ok(Command::ListParameters(reply)) => {
                    let _ = reply.send(self.list_parameters());
                }
                Ok(Command::SetParameter(id, value)) => {
                    let value = value.clamp(0.0, 1.0);
                    if let Some(controller) = &self.controller {
                        unsafe {
                            controller.setParamNormalized(id, value);
                        }
                    }
                    self.handler.push_host_edit(id, value);
                }
                Ok(Command::Show) => {
                    if let Some(window) = &window {
                        window.raise();
                    } else {
                        let result = self
                            .controller
                            .as_ref()
                            .ok_or("Plugin has no editor controller".to_owned())
                            .and_then(|controller| Window::open(controller, &self.name));
                        match result {
                            Ok(created) => {
                                window = Some(created);
                                last_state_poll = Instant::now();
                                self.message(handle, "Native editor opened".into());
                            }
                            Err(error) => {
                                self.message(handle, error);
                            }
                        }
                    }
                }
                Ok(Command::Hide) => {
                    if window.take().is_some() {
                        handle.push_midi_key(super::EditorMidiKey::Release);
                        self.refresh_watched_preset(
                            handle,
                            &mut preset_revision,
                            &mut preset_dirty,
                            &mut last_state_poll,
                        );
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            for _ in 0..feedback.slots() {
                let Ok((id, normalized)) = feedback.pop() else {
                    break;
                };
                if let Some(controller) = &self.controller {
                    unsafe {
                        controller.setParamNormalized(id, normalized);
                        if let Some((param, value)) = &watched
                            && *param == id
                        {
                            value.store(
                                controller.normalizedParamToPlain(id, normalized).to_bits(),
                                Ordering::Relaxed,
                            );
                        }
                    }
                }
            }
            if window.as_mut().is_some_and(|window| !window.tick(handle)) {
                window = None;
                handle.push_midi_key(super::EditorMidiKey::Release);
                self.refresh_watched_preset(
                    handle,
                    &mut preset_revision,
                    &mut preset_dirty,
                    &mut last_state_poll,
                );
            }
            handle.visible.store(window.is_some(), Ordering::Release);
            #[cfg(target_os = "linux")]
            if let Some(redo) = window.as_mut().and_then(|w| w.history.take()) {
                // Capture chunk-only edits before the UI decides which commit to undo.
                match self.refresh_project_preset(handle) {
                    Ok(_) => handle.push_midi_key(super::EditorMidiKey::History { redo }),
                    Err(error) => self.message(handle, error),
                }
            }
            let flags = self.handler.restart.swap(0, Ordering::Relaxed);
            if flags & RestartFlags_::kLatencyChanged != 0 {
                if let Err(error) = handle.latency.restart(|| {
                    let samples = self.reactivate_latency()?;
                    // Some plugins announce their latency again during setActive.
                    self.handler
                        .restart
                        .fetch_and(!RestartFlags_::kLatencyChanged, Ordering::AcqRel);
                    Ok(samples)
                }) {
                    self.message(handle, error);
                }
            }
            // Per VST3 spec, kParamValuesChanged notifies the host to re-read parameter values.
            // Only forward controller values back to DSP for split-controller plugins; for
            // single-component plugins (e.g. DPF / VANIX) the processor already holds the new
            // state and re-pushing controller values risks overwriting or resetting it.
            if flags & RestartFlags_::kParamValuesChanged != 0 && self.separate_controller {
                self.sync_parameters();
            }
            if self.handler.take_resync_overflow() {
                if self.handler.has_edit_space(64) {
                    self.sync_parameters();
                } else {
                    self.handler.mark_resync_overflow();
                }
            }
            if let Some((seq, id, normalized)) = self.handler.last_touched()
                && seq != last_touch_seq
            {
                last_touch_seq = seq;
                let (title, units) = self.parameter_meta(id);
                if let Ok(mut slot) = handle.last_touched.lock() {
                    *slot = Some(super::VstTouchedParam {
                        sequence: seq,
                        id,
                        title,
                        units,
                        normalized,
                    });
                }
            }
            if let Some(last) = preset_revision {
                let revision = self.handler.revision();
                let dirty = self.handler.dirty_seq();
                // DPF/WebView2 plugins (e.g. VANIX) update internal chunk state via custom
                // messages without firing performEdit or setDirty; poll gently while open.
                let open_poll_due =
                    window.is_some() && last_state_poll.elapsed() >= Duration::from_secs(2);
                if revision != last
                    || dirty != preset_dirty
                    || flags & RestartFlags_::kParamValuesChanged != 0
                    || open_poll_due
                {
                    self.refresh_watched_preset(
                        handle,
                        &mut preset_revision,
                        &mut preset_dirty,
                        &mut last_state_poll,
                    );
                }
            }
            if flags & (1 | 2 | 16) != 0 {
                self.message(
                    handle,
                    "Plugin requested a DSP configuration change; reload it from [+]".into(),
                );
            }
        }
        // Destroy view/frame before disconnecting and terminating component/controller.
        drop(window);
    }
    fn refresh_watched_preset(
        &self,
        handle: &EditorHandle,
        preset_revision: &mut Option<u64>,
        preset_dirty: &mut u64,
        last_state_poll: &mut Instant,
    ) {
        if preset_revision.is_some() {
            let _ = self.refresh_project_preset(handle);
            *preset_revision = Some(self.handler.revision());
            *preset_dirty = self.handler.dirty_seq();
            *last_state_poll = Instant::now();
        }
    }

    fn list_parameters(&self) -> Result<Vec<super::VstParamInfo>, String> {
        let Some(controller) = &self.controller else {
            return Ok(Vec::new());
        };
        let mut list = Vec::new();
        unsafe {
            for index in 0..controller.getParameterCount().clamp(0, 16384) {
                let mut info: ParameterInfo = std::mem::zeroed();
                if controller.getParameterInfo(index, &mut info) != kResultOk {
                    continue;
                }
                let hidden_or_ro = (ParameterInfo_::ParameterFlags_::kIsReadOnly
                    | ParameterInfo_::ParameterFlags_::kIsHidden)
                    as i32;
                if info.flags & hidden_or_ro != 0 {
                    continue;
                }
                let title = super::state::utf16_cstr(&info.title);
                if title.is_empty() {
                    continue;
                }
                list.push(super::VstParamInfo {
                    id: info.id,
                    title,
                    units: super::state::utf16_cstr(&info.units),
                    normalized: controller.getParamNormalized(info.id).clamp(0.0, 1.0),
                });
            }
        }
        Ok(list)
    }

    fn message(&self, handle: &EditorHandle, text: String) {
        if let Ok(mut message) = handle.message.lock() {
            *message = Some(text);
        }
    }
}

pub(crate) use super::state::sync_state;
