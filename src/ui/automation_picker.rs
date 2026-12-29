//! Automation picker by Component → Parameter (Mixer, VST3, and native devices)
//! with async VST3 parameter caching so GPUI rendering never blocks.
use super::DawApp;
use crate::audio::vst3::VstParamInfo;
use elevate::musical::{
    fx::{FxId, FxKind, FxNode},
    model::InstrumentId,
    track::{TrackDevice, TrackId},
    track_automation::AutomationParam,
};
use gpui::{
    AppContext, Context, Entity, Pixels, Point, Subscription, Window,
    component::input::{InputEvent, InputState},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::ui) enum VstParamCacheKey {
    Instrument(InstrumentId),
    Fx(FxId),
}

#[derive(Debug, Clone)]
pub(in crate::ui) enum VstParamCacheEntry {
    Loading,
    Loaded(Vec<VstParamInfo>),
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) enum AutomationComponentId {
    Mixer,
    Instrument(InstrumentId),
    Fx(FxId),
}

#[derive(Debug, Clone)]
pub(in crate::ui) struct AutomationComponent {
    pub id: AutomationComponentId,
    pub name: String,
    pub badge: &'static str,
    pub active_lanes: usize,
}

#[derive(Debug, Clone)]
pub(in crate::ui) struct AutomationParamEntry {
    pub param: AutomationParam,
    pub name: String,
    pub group: Option<String>,
    pub units: String,
    pub has_points: bool,
    pub is_last_touched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum PickerParamStatus {
    Ready,
    LoadingVst,
    VstUnavailable,
}

pub(in crate::ui) struct AutomationPickerState {
    pub track_index: usize,
    pub track_id: TrackId,
    pub position: Point<Pixels>,
    pub selected_component: AutomationComponentId,
    pub filter_input: Entity<InputState>,
    pub _filter_sub: Subscription,
}

fn collect_chain_nodes<'a>(nodes: &'a [FxNode], out: &mut Vec<&'a FxNode>) {
    for node in nodes {
        out.push(node);
        if let Some(children) = node.children() {
            collect_chain_nodes(children, out);
        }
    }
}

/// Live piano parameter indices applied in real time by the audio engine.
const PIANO_AUTOMATABLE_INDICES: &[usize] = &[0, 1, 2, 3, 4, 5, 6, 7, 8, 14, 15, 16, 17];

impl DawApp {
    pub(in crate::ui) fn vst_editor_for_instrument(
        &self,
        id: InstrumentId,
    ) -> Option<&crate::audio::vst3::EditorHandle> {
        if self.vst.id == id {
            self.vst.editor()
        } else {
            self.vst_instances.get(&id).and_then(|inst| inst.editor())
        }
    }

    pub(in crate::ui) fn ensure_vst_params_loaded(
        &mut self,
        key: VstParamCacheKey,
        cx: &mut Context<Self>,
    ) {
        if matches!(
            self.vst_param_cache.get(&key),
            Some(VstParamCacheEntry::Loading | VstParamCacheEntry::Loaded(_))
        ) {
            return;
        }
        let editor = match key {
            VstParamCacheKey::Instrument(inst_id) => {
                self.vst_editor_for_instrument(inst_id).cloned()
            }
            VstParamCacheKey::Fx(fx_id) => self
                .vst_effects
                .instances
                .get(&fx_id)
                .map(|effect| effect.editor.clone()),
        };
        let Some(editor) = editor else {
            self.vst_param_cache.insert(key, VstParamCacheEntry::Failed);
            return;
        };
        self.vst_param_cache
            .insert(key, VstParamCacheEntry::Loading);
        let work = cx.background_spawn(async move { editor.list_parameters() });
        let task = cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.vst_param_tasks.remove(&key);
                match result {
                    Ok(params) => {
                        this.vst_param_cache
                            .insert(key, VstParamCacheEntry::Loaded(params));
                    }
                    Err(_) => {
                        this.vst_param_cache.insert(key, VstParamCacheEntry::Failed);
                    }
                }
                cx.notify();
            });
        });
        self.vst_param_tasks.insert(key, task);
    }

    pub(in crate::ui) fn cached_vst_param_title(
        &self,
        key: VstParamCacheKey,
        param_id: u32,
    ) -> Option<&str> {
        let VstParamCacheEntry::Loaded(params) = self.vst_param_cache.get(&key)? else {
            return None;
        };
        params
            .iter()
            .find(|p| p.id == param_id)
            .map(|p| p.title.as_str())
    }

    pub(in crate::ui) fn open_automation_picker(
        &mut self,
        track_index: usize,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(track) = self.tracks.get(track_index) else {
            return;
        };
        let track_id = track.id;
        let track_instrument = track.instrument;
        let active_param = self.timeline.active_automation_param(track_id);
        let selected_component = match active_param {
            AutomationParam::Volume | AutomationParam::Pan | AutomationParam::Send(_) => {
                AutomationComponentId::Mixer
            }
            AutomationParam::InstrumentParam(_) => track_instrument
                .map(AutomationComponentId::Instrument)
                .unwrap_or(AutomationComponentId::Mixer),
            AutomationParam::FxParam { fx, .. } => {
                if track.chain.find(fx).is_some() {
                    AutomationComponentId::Fx(fx)
                } else {
                    AutomationComponentId::Mixer
                }
            }
        };
        self.select_track(track_index, false, false);

        let filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search parameter…"));
        filter_input.update(cx, |input, cx| input.focus(window, cx));
        let filter_sub = cx.subscribe(&filter_input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });

        self.automation_picker = Some(AutomationPickerState {
            track_index,
            track_id,
            position,
            selected_component: selected_component.clone(),
            filter_input,
            _filter_sub: filter_sub,
        });
        self.prefetch_vst_params_for_component(&selected_component, cx);
        cx.notify();
    }

    pub(in crate::ui) fn close_automation_picker(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.automation_picker.take().is_some() {
            window.focus(&self.focus_handle, cx);
            cx.notify();
        }
    }

    pub(in crate::ui) fn select_automation_picker_component(
        &mut self,
        component: AutomationComponentId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filter_entity = if let Some(picker) = &mut self.automation_picker {
            picker.selected_component = component.clone();
            Some(picker.filter_input.clone())
        } else {
            None
        };
        if let Some(input) = filter_entity {
            input.update(cx, |state, cx| {
                state.set_value("", window, cx);
                state.focus(window, cx);
            });
        }
        self.prefetch_vst_params_for_component(&component, cx);
        cx.notify();
    }

    fn prefetch_vst_params_for_component(
        &mut self,
        component: &AutomationComponentId,
        cx: &mut Context<Self>,
    ) {
        match *component {
            AutomationComponentId::Instrument(inst_id) if self.is_vst_id(inst_id) => {
                self.ensure_vst_params_loaded(VstParamCacheKey::Instrument(inst_id), cx);
            }
            AutomationComponentId::Fx(fx_id) if self.vst_effects.instances.contains_key(&fx_id) => {
                self.ensure_vst_params_loaded(VstParamCacheKey::Fx(fx_id), cx);
            }
            _ => {}
        }
    }

    pub(in crate::ui) fn choose_automation_picker_param(
        &mut self,
        track_id: TrackId,
        param: AutomationParam,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(idx) = self.tracks.iter().position(|t| t.id == track_id) {
            self.select_track(idx, false, false);
        }
        self.timeline.set_track_automation_param(track_id, param);
        self.timeline.automation_mode = true;
        self.timeline.region_tool = false;
        let label = self.automation_param_label_for_track(track_id, param);
        self.status_message =
            format!("⚡ Automation: {label} · click on the track to add or drag points");
        self.close_automation_picker(window, cx);
    }

    pub(in crate::ui) fn clear_automation_lane_for_track(
        &mut self,
        track_id: TrackId,
        param: AutomationParam,
    ) {
        let track_name = self
            .tracks
            .iter()
            .find(|t| t.id == track_id)
            .map(|t| t.name.to_string())
            .unwrap_or_else(|| "Track".into());
        let label = self.automation_param_label_for_track(track_id, param);
        self.timeline.automation.clear_lane(track_id, param);
        self.publish_track_automation(track_id);
        self.refresh_project_dirty();
        self.status_message = format!("{track_name}: {label} automation cleared");
    }

    pub(in crate::ui) fn automation_picker_key(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.automation_picker.is_none() {
            return false;
        }
        if event.keystroke.key == "escape" {
            self.close_automation_picker(window, cx);
            cx.stop_propagation();
            return true;
        }
        false
    }

    /// Ordered list of automatable components for `track_index` (Mixer, Instrument, FX).
    pub(in crate::ui) fn automation_components_for_track(
        &self,
        track_index: usize,
    ) -> Vec<AutomationComponent> {
        let Some(track) = self.tracks.get(track_index) else {
            return Vec::new();
        };
        let track_auto = self.timeline.automation.track(track.id);
        let count_lanes = |pred: &dyn Fn(AutomationParam) -> bool| -> usize {
            let Some(auto) = track_auto else {
                return 0;
            };
            let mut n = 0;
            auto.for_each_non_empty(|p, _| {
                if pred(p) {
                    n += 1;
                }
            });
            n
        };

        let mut out = vec![AutomationComponent {
            id: AutomationComponentId::Mixer,
            name: "Mixer".into(),
            badge: "Track",
            active_lanes: count_lanes(&|p| {
                matches!(
                    p,
                    AutomationParam::Volume | AutomationParam::Pan | AutomationParam::Send(_)
                )
            }),
        }];

        if let Some(inst_id) = track.instrument {
            let (name, badge) = if self.is_vst_id(inst_id) {
                (self.vst_name(inst_id).to_string(), "VST3")
            } else if self.is_synth_id(inst_id) {
                (
                    format!(
                        "{} · {}",
                        self.synth_family(inst_id),
                        self.synth_name(inst_id).trim_start_matches("Lab 440 · ")
                    ),
                    "Native",
                )
            } else if self.is_sampler_id(inst_id) {
                let s_name = if inst_id == self.active_sampler_id {
                    self.sampler.name()
                } else {
                    self.sampler_instances
                        .get(&inst_id)
                        .map_or("Hay Sampler", |s| s.name())
                };
                (format!("Sampler · {s_name}"), "Native")
            } else if self.is_piano_id(inst_id) {
                let p_name = if inst_id == self.instrument.id() {
                    self.instrument.active_name()
                } else {
                    self.piano_instances
                        .get(&inst_id)
                        .map_or("Hay Piano", |p| p.active_name())
                };
                (p_name.to_string(), "Native")
            } else {
                ("Instrument".to_string(), "Native")
            };
            out.push(AutomationComponent {
                id: AutomationComponentId::Instrument(inst_id),
                name,
                badge,
                active_lanes: count_lanes(&|p| matches!(p, AutomationParam::InstrumentParam(_))),
            });
        }

        let mut nodes = Vec::new();
        collect_chain_nodes(track.chain.nodes(), &mut nodes);
        for node in nodes {
            let badge = if self.vst_effects.instances.contains_key(&node.id) {
                Some("VST3 FX")
            } else if self.lua_components.instances.contains_key(&node.id) {
                Some("Hay FX")
            } else if matches!(
                &node.kind,
                FxKind::Effect {
                    plugin_id: TrackDevice::Hay { catalog_id },
                    ..
                } if catalog_id == "hay.utility"
            ) {
                Some("Native")
            } else {
                None
            };
            if let Some(badge) = badge {
                let fx_id = node.id;
                out.push(AutomationComponent {
                    id: AutomationComponentId::Fx(fx_id),
                    name: node.name.clone(),
                    badge,
                    active_lanes: count_lanes(
                        &|p| matches!(p, AutomationParam::FxParam { fx, .. } if fx == fx_id),
                    ),
                });
            }
        }
        out
    }

    /// Full list of automatable parameters for a component on `track_index`.
    pub(in crate::ui) fn automation_params_for_component(
        &self,
        track_index: usize,
        component: &AutomationComponentId,
    ) -> (Vec<AutomationParamEntry>, PickerParamStatus) {
        let Some(track) = self.tracks.get(track_index) else {
            return (Vec::new(), PickerParamStatus::Ready);
        };
        let track_id = track.id;
        let has_pts = |p: AutomationParam| self.timeline.automation.has_points(track_id, p);
        let mut out: Vec<AutomationParamEntry> = Vec::new();
        let mut status = PickerParamStatus::Ready;

        match *component {
            AutomationComponentId::Mixer => {
                out.push(AutomationParamEntry {
                    param: AutomationParam::Volume,
                    name: "Volume".into(),
                    group: Some("Mix".into()),
                    units: "dB".into(),
                    has_points: has_pts(AutomationParam::Volume),
                    is_last_touched: false,
                });
                out.push(AutomationParamEntry {
                    param: AutomationParam::Pan,
                    name: "Pan".into(),
                    group: Some("Mix".into()),
                    units: "L/R".into(),
                    has_points: has_pts(AutomationParam::Pan),
                    is_last_touched: false,
                });
                if !track.is_return() {
                    for ret in self.tracks.iter().filter(|t| t.is_return()) {
                        let p = AutomationParam::Send(ret.id);
                        out.push(AutomationParamEntry {
                            param: p,
                            name: format!("Send → {}", ret.name),
                            group: Some("Sends".into()),
                            units: "%".into(),
                            has_points: has_pts(p),
                            is_last_touched: false,
                        });
                    }
                }
            }
            AutomationComponentId::Instrument(inst_id) => {
                if self.is_vst_id(inst_id) {
                    let touched = self
                        .vst_editor_for_instrument(inst_id)
                        .and_then(|ed| ed.last_touched());
                    if let Some(t) = &touched {
                        let p = AutomationParam::InstrumentParam(t.id);
                        out.push(AutomationParamEntry {
                            param: p,
                            name: t.title.clone(),
                            group: Some("Last touched".into()),
                            units: t.units.clone(),
                            has_points: has_pts(p),
                            is_last_touched: true,
                        });
                    }
                    let key = VstParamCacheKey::Instrument(inst_id);
                    match self.vst_param_cache.get(&key) {
                        Some(VstParamCacheEntry::Loaded(list)) => {
                            for info in list {
                                let p = AutomationParam::InstrumentParam(info.id);
                                if out.iter().any(|e| e.param == p) {
                                    continue;
                                }
                                out.push(AutomationParamEntry {
                                    param: p,
                                    name: info.title.clone(),
                                    group: None,
                                    units: info.units.clone(),
                                    has_points: has_pts(p),
                                    is_last_touched: false,
                                });
                            }
                        }
                        Some(VstParamCacheEntry::Loading) | None => {
                            status = PickerParamStatus::LoadingVst;
                        }
                        Some(VstParamCacheEntry::Failed) => {
                            status = PickerParamStatus::VstUnavailable;
                        }
                    }
                    // Ensure existing curves always remain visible.
                    if let Some(track_auto) = self.timeline.automation.track(track_id) {
                        for (&param, lane) in &track_auto.extra {
                            if !lane.is_empty()
                                && matches!(param, AutomationParam::InstrumentParam(_))
                                && !out.iter().any(|e| e.param == param)
                            {
                                out.push(AutomationParamEntry {
                                    param,
                                    name: self.automation_param_short_name(track_id, param),
                                    group: Some("Active".into()),
                                    units: String::new(),
                                    has_points: true,
                                    is_last_touched: false,
                                });
                            }
                        }
                    }
                } else if self.is_synth_id(inst_id) {
                    for spec in self.synth_automation_params(inst_id) {
                        let p = AutomationParam::InstrumentParam(u32::from(spec.id));
                        out.push(AutomationParamEntry {
                            param: p,
                            name: spec.label.into(),
                            group: Some(spec.group.into()),
                            units: String::new(),
                            has_points: has_pts(p),
                            is_last_touched: false,
                        });
                    }
                } else if self.is_sampler_id(inst_id) {
                    for &id in elevate::devices::sampler::AUTOMATABLE_IDS {
                        let spec = elevate::devices::sampler::PARAMS[id];
                        let p = AutomationParam::InstrumentParam(id as u32);
                        out.push(AutomationParamEntry {
                            param: p,
                            name: spec.name.into(),
                            group: Some("Sampler".into()),
                            units: spec.unit.into(),
                            has_points: has_pts(p),
                            is_last_touched: false,
                        });
                    }
                } else if self.is_piano_id(inst_id) {
                    let extra: &[usize] = if self.is_coopiano_id(inst_id) {
                        &[18, 19]
                    } else {
                        &[]
                    };
                    for &idx in PIANO_AUTOMATABLE_INDICES.iter().chain(extra) {
                        if let Some(spec) = crate::instruments::piano_params::SPECS.get(idx) {
                            let p = AutomationParam::InstrumentParam(idx as u32);
                            out.push(AutomationParamEntry {
                                param: p,
                                name: spec.label.into(),
                                group: Some("Piano".into()),
                                units: spec.unit.trim().into(),
                                has_points: has_pts(p),
                                is_last_touched: false,
                            });
                        }
                    }
                }
            }
            AutomationComponentId::Fx(fx_id) => {
                if let Some(effect) = self.vst_effects.instances.get(&fx_id) {
                    if let Some(t) = effect.editor.last_touched() {
                        let p = AutomationParam::FxParam {
                            fx: fx_id,
                            param: t.id,
                        };
                        out.push(AutomationParamEntry {
                            param: p,
                            name: t.title,
                            group: Some("Last touched".into()),
                            units: t.units,
                            has_points: has_pts(p),
                            is_last_touched: true,
                        });
                    }
                    let key = VstParamCacheKey::Fx(fx_id);
                    match self.vst_param_cache.get(&key) {
                        Some(VstParamCacheEntry::Loaded(list)) => {
                            for info in list {
                                let p = AutomationParam::FxParam {
                                    fx: fx_id,
                                    param: info.id,
                                };
                                if out.iter().any(|e| e.param == p) {
                                    continue;
                                }
                                out.push(AutomationParamEntry {
                                    param: p,
                                    name: info.title.clone(),
                                    group: None,
                                    units: info.units.clone(),
                                    has_points: has_pts(p),
                                    is_last_touched: false,
                                });
                            }
                        }
                        Some(VstParamCacheEntry::Loading) | None => {
                            status = PickerParamStatus::LoadingVst;
                        }
                        Some(VstParamCacheEntry::Failed) => {
                            status = PickerParamStatus::VstUnavailable;
                        }
                    }
                    if let Some(track_auto) = self.timeline.automation.track(track_id) {
                        for (&param, lane) in &track_auto.extra {
                            if !lane.is_empty()
                                && matches!(param, AutomationParam::FxParam { fx, .. } if fx == fx_id)
                                && !out.iter().any(|e| e.param == param)
                            {
                                out.push(AutomationParamEntry {
                                    param,
                                    name: self.automation_param_short_name(track_id, param),
                                    group: Some("Active".into()),
                                    units: String::new(),
                                    has_points: true,
                                    is_last_touched: false,
                                });
                            }
                        }
                    }
                } else if let Some(comp) = self.lua_components.instances.get(&fx_id) {
                    for ctrl in &comp.descriptor().controls {
                        let p = AutomationParam::FxParam {
                            fx: fx_id,
                            param: ctrl.id,
                        };
                        out.push(AutomationParamEntry {
                            param: p,
                            name: ctrl.label.clone(),
                            group: Some("Hay FX".into()),
                            units: ctrl.unit.clone(),
                            has_points: has_pts(p),
                            is_last_touched: false,
                        });
                    }
                } else if let Some(node) = track.chain.find(fx_id)
                    && matches!(
                        &node.kind,
                        FxKind::Effect {
                            plugin_id: TrackDevice::Hay { catalog_id },
                            ..
                        } if catalog_id == "hay.utility"
                    )
                {
                    let p = AutomationParam::FxParam {
                        fx: fx_id,
                        param: 0,
                    };
                    out.push(AutomationParamEntry {
                        param: p,
                        name: "Gain".into(),
                        group: Some("Utility".into()),
                        units: "x".into(),
                        has_points: has_pts(p),
                        is_last_touched: false,
                    });
                }
            }
        }

        (out, status)
    }

    /// Parameter name only (without the component prefix).
    pub(in crate::ui) fn automation_param_short_name(
        &self,
        track_id: TrackId,
        param: AutomationParam,
    ) -> String {
        match param {
            AutomationParam::Volume => "Volume".into(),
            AutomationParam::Pan => "Pan".into(),
            AutomationParam::Send(target) => self
                .tracks
                .iter()
                .find(|t| t.id == target)
                .map(|t| format!("→ {}", t.name))
                .unwrap_or_else(|| param.short_label()),
            AutomationParam::FxParam { fx, param: pid } => {
                if let Some(comp) = self.lua_components.instances.get(&fx)
                    && let Some(ctrl) = comp.descriptor().controls.iter().find(|c| c.id == pid)
                {
                    return ctrl.label.clone();
                }
                if let Some(title) = self.cached_vst_param_title(VstParamCacheKey::Fx(fx), pid) {
                    return title.to_string();
                }
                if let Some(effect) = self.vst_effects.instances.get(&fx)
                    && let Some(touched) = effect.editor.last_touched()
                    && touched.id == pid
                {
                    return touched.title;
                }
                if pid == 0
                    && self
                        .tracks
                        .iter()
                        .find_map(|t| t.chain.find(fx))
                        .is_some_and(|n| {
                            matches!(
                                &n.kind,
                                FxKind::Effect {
                                    plugin_id: TrackDevice::Hay { catalog_id },
                                    ..
                                } if catalog_id == "hay.utility"
                            )
                        })
                {
                    return "Gain".into();
                }
                format!("P{pid}")
            }
            AutomationParam::InstrumentParam(pid) => {
                let inst_id = self
                    .tracks
                    .iter()
                    .find(|t| t.id == track_id)
                    .and_then(|t| t.instrument);
                if let Some(inst_id) = inst_id {
                    if self.is_vst_id(inst_id) {
                        if let Some(title) =
                            self.cached_vst_param_title(VstParamCacheKey::Instrument(inst_id), pid)
                        {
                            return title.to_string();
                        }
                        if let Some(touched) = self
                            .vst_editor_for_instrument(inst_id)
                            .and_then(|ed| ed.last_touched())
                            && touched.id == pid
                        {
                            return touched.title;
                        }
                    } else if self.is_synth_id(inst_id) {
                        if let Ok(id16) = u16::try_from(pid)
                            && let Some(label) = self
                                .synth_automation_params(inst_id)
                                .find(|spec| spec.id == id16)
                                .map(|spec| spec.label)
                                .or_else(|| elevate::devices::synth::param_label(id16))
                        {
                            return label.to_string();
                        }
                    } else if self.is_sampler_id(inst_id) {
                        if let Some(spec) = elevate::devices::sampler::PARAMS.get(pid as usize) {
                            return spec.name.to_string();
                        }
                    } else if self.is_piano_id(inst_id)
                        && let Some(spec) =
                            crate::instruments::piano_params::SPECS.get(pid as usize)
                    {
                        return spec.label.to_string();
                    }
                }
                format!("P{pid}")
            }
        }
    }

    /// Full `Component · Parameter` label resolved for a specific track.
    pub(in crate::ui) fn automation_param_label_for_track(
        &self,
        track_id: TrackId,
        param: AutomationParam,
    ) -> String {
        match param {
            AutomationParam::Volume => "Vol".into(),
            AutomationParam::Pan => "Pan".into(),
            AutomationParam::Send(target) => self
                .tracks
                .iter()
                .find(|t| t.id == target)
                .map(|t| format!("→ {}", t.name))
                .unwrap_or_else(|| param.short_label()),
            AutomationParam::FxParam { fx, .. } => {
                let fx_name = self
                    .tracks
                    .iter()
                    .find_map(|t| t.chain.find(fx))
                    .or_else(|| self.master_chain.find(fx))
                    .map(|n| n.name.as_str())
                    .unwrap_or("FX");
                let pname = self.automation_param_short_name(track_id, param);
                format!("{fx_name} · {pname}")
            }
            AutomationParam::InstrumentParam(_) => {
                let inst_name = self
                    .tracks
                    .iter()
                    .find(|t| t.id == track_id)
                    .and_then(|t| t.instrument)
                    .map(|inst_id| {
                        if self.is_vst_id(inst_id) {
                            self.vst_name(inst_id).to_string()
                        } else if self.is_synth_id(inst_id) {
                            self.synth_name(inst_id).to_string()
                        } else if self.is_sampler_id(inst_id) {
                            "Sampler".to_string()
                        } else if self.is_piano_id(inst_id) {
                            if inst_id == self.instrument.id() {
                                self.instrument.active_name().to_string()
                            } else {
                                self.piano_instances
                                    .get(&inst_id)
                                    .map_or("Piano".into(), |p| p.active_name().to_string())
                            }
                        } else {
                            "Inst".to_string()
                        }
                    })
                    .unwrap_or_else(|| "Inst".into());
                let pname = self.automation_param_short_name(track_id, param);
                format!("{inst_name} · {pname}")
            }
        }
    }
}
