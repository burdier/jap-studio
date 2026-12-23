//! Deep cloning helpers for FX subtrees, duplicated tracks, instruments, and track automation.
use crate::{
    audio::{
        device::AudioConfig,
        effects::{ComponentEffect, Effect},
        vst3::scan,
    },
    ui::DawApp,
};
use elevate::musical::{
    fx::{FxChain, FxEdit, FxId, FxKind, FxNode, FxPlacement},
    model::InstrumentId,
    track::{TrackDevice, TrackId},
    track_automation::{AutomationParam, TrackAutomation},
};
use gpui::{AppContext, Context};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};

pub(in crate::ui) struct PendingVstInstrumentClone {
    pub track: TrackId,
    pub bundle: PathBuf,
    pub class: Option<String>,
    pub preset: Option<elevate::musical::fx::VstPreset>,
}

#[derive(Default)]
pub(in crate::ui) struct PendingFxClones {
    pub duplicate: Option<(TrackId, FxId)>,
    pub vst_fx_tracks: Vec<TrackId>,
    pub vst_fx_loading: HashSet<TrackId>,
    pub vst_inst_clones: Vec<PendingVstInstrumentClone>,
}

impl PendingFxClones {
    pub(in crate::ui) fn clear(&mut self) {
        self.duplicate = None;
        self.vst_fx_tracks.clear();
        self.vst_fx_loading.clear();
        self.vst_inst_clones.clear();
    }

    pub(in crate::ui) fn is_track_pending_vst(&self, id: TrackId) -> bool {
        self.vst_fx_tracks.contains(&id) || self.vst_fx_loading.contains(&id)
    }
}

pub(in crate::ui) fn collect_fx_ids(node: &FxNode, out: &mut Vec<FxId>) {
    out.push(node.id);
    if let Some(children) = node.children() {
        for child in children {
            collect_fx_ids(child, out);
        }
    }
}

pub(in crate::ui) fn collect_chain_fx_ids(chain: &FxChain) -> Vec<FxId> {
    let mut out = Vec::new();
    for node in chain.nodes() {
        collect_fx_ids(node, &mut out);
    }
    out
}

pub(in crate::ui) fn node_contains_vst(node: &FxNode) -> bool {
    matches!(
        node.kind,
        FxKind::Effect {
            plugin_id: TrackDevice::Vst3 { .. },
            ..
        }
    ) || node
        .children()
        .is_some_and(|children| children.iter().any(node_contains_vst))
}

/// Copies a track's automation onto a duplicated track, remapping every `FxParam` lane
/// from the source chain's `FxId` to the duplicated chain's fresh `FxId`.
pub(in crate::ui) fn remap_duplicated_track_automation(
    source: &TrackAutomation,
    orig_chain: &FxChain,
    dup_chain: &FxChain,
) -> TrackAutomation {
    let fx_map: HashMap<FxId, FxId> = collect_chain_fx_ids(orig_chain)
        .into_iter()
        .zip(collect_chain_fx_ids(dup_chain))
        .collect();
    let mut extra = BTreeMap::new();
    for (&param, lane) in &source.extra {
        if lane.is_empty() {
            continue;
        }
        match param {
            AutomationParam::FxParam { fx, param } => {
                if let Some(&new_fx) = fx_map.get(&fx) {
                    extra.insert(AutomationParam::FxParam { fx: new_fx, param }, lane.clone());
                }
            }
            other => {
                extra.insert(other, lane.clone());
            }
        }
    }
    TrackAutomation {
        volume: source.volume.clone(),
        pan: source.pan.clone(),
        extra,
        modulation: Default::default(),
    }
}

/// Prepares fresh VST3 `Effect` instances for every VST3 node in `nodes` (recursively).
/// Restores captured presets when available, or falls back to a fresh default instance when a
/// plugin does not expose state capture.
pub(in crate::ui) fn prepare_vst_nodes(
    nodes: &[FxNode],
    config: &AudioConfig,
) -> Result<BTreeMap<FxId, Arc<Effect>>, String> {
    fn collect_vsts<'a>(nodes: &'a [FxNode], out: &mut Vec<(&'a FxNode, &'a str)>) {
        for node in nodes {
            if let FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { class_id },
                ..
            } = &node.kind
            {
                out.push((node, class_id));
            }
            if let Some(children) = node.children() {
                collect_vsts(children, out);
            }
        }
    }

    let mut targets = Vec::new();
    collect_vsts(nodes, &mut targets);
    let mut ready = BTreeMap::new();
    if targets.is_empty() {
        return Ok(ready);
    }
    let plugins = scan::discover();
    for (node, class) in targets {
        let plugin = plugins
            .iter()
            .filter(|p| !p.instrument && p.class_id.eq_ignore_ascii_case(class))
            .min_by_key(|p| p.bridged)
            .ok_or_else(|| {
                format!(
                    "Missing VST3 effect {} ({class}) on this machine",
                    node.name
                )
            })?;
        let effect = if let Some(preset) = node.vst_preset.clone() {
            Effect::restore_project(
                plugin.bundle.clone(),
                plugin.class_id.clone(),
                preset,
                config,
            )
            .map_err(|e| format!("{}: {e}", node.name))?
        } else {
            let effect = Effect::prepare(&plugin.bundle, &plugin.class_id, config)
                .map_err(|e| format!("{}: {e}", node.name))?;
            let _ = effect.editor.watch_state(None);
            effect
        };
        ready.insert(node.id, effect);
    }
    Ok(ready)
}

impl DawApp {
    pub(in crate::ui) fn drain_pending_fx_clones(&mut self, cx: &mut Context<Self>) {
        if let Some((track, id)) = self.fx.clones.duplicate.take() {
            self.duplicate_fx_node_async(track, id, cx);
        }
        if !self.fx.clones.vst_fx_tracks.is_empty() {
            let ids = std::mem::take(&mut self.fx.clones.vst_fx_tracks);
            self.prepare_duplicated_tracks_fx_async(ids, cx);
        }
        if self.vst_task.is_none() && !self.fx.clones.vst_inst_clones.is_empty() {
            let next = self.fx.clones.vst_inst_clones.remove(0);
            if self
                .tracks
                .iter()
                .any(|t| t.id == next.track && t.instrument.is_none())
            {
                self.load_vst_class_with_preset(
                    next.bundle,
                    Some(next.track),
                    next.class,
                    next.preset,
                    cx,
                );
            }
        }
    }

    /// Recursively prepares independent `ComponentEffect` instances for every Lua component
    /// inside `node` and its descendants that does not already have a live instance.
    pub(in crate::ui) fn prepare_subtree_components(
        &self,
        node: &FxNode,
        out: &mut BTreeMap<FxId, Arc<ComponentEffect>>,
    ) -> Result<(), String> {
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        if let FxKind::Effect {
            plugin_id: TrackDevice::Hay { catalog_id },
            parameters,
        } = &node.kind
            && !out.contains_key(&node.id)
            && let Some(descriptor) = self.lua_components.registry.get(catalog_id)
        {
            let effect = ComponentEffect::prepare_patch(
                descriptor.clone(),
                rate,
                node.dsp_patch.as_deref(),
            )?;
            for (&parameter, &value) in parameters {
                let _ = effect.set(parameter, value);
            }
            out.insert(node.id, effect);
        }
        if let Some(children) = node.children() {
            for child in children {
                self.prepare_subtree_components(child, out)?;
            }
        }
        Ok(())
    }

    pub(in crate::ui) fn prepare_missing_track_lua_components(&mut self) {
        let mut prepared = self.lua_components.instances.clone();
        for track in &self.tracks {
            for node in track.chain.nodes() {
                if let Err(err) = self.prepare_subtree_components(node, &mut prepared) {
                    self.status_message = format!("FX duplicate: {err}");
                }
            }
        }
        for node in self.master_chain.nodes() {
            if let Err(err) = self.prepare_subtree_components(node, &mut prepared) {
                self.status_message = format!("Master FX: {err}");
            }
        }
        self.lua_components.instances = prepared;
    }

    pub(in crate::ui) fn duplicate_fx_node_async(
        &mut self,
        track: TrackId,
        orig_id: FxId,
        cx: &mut Context<Self>,
    ) {
        let Some(captured) = self.capture_live_fx_chain(track) else {
            return;
        };
        let Some(src_node) = captured.find(orig_id).cloned() else {
            return;
        };
        let mut cloned = src_node.duplicate();
        cloned.name.push_str(" copy");
        let label = cloned.name.clone();
        let temp_chain = match FxChain::restore(vec![cloned.clone()]) {
            Ok(chain) => chain,
            Err(err) => {
                self.status_message = err;
                return;
            }
        };
        let config = self.settings.audio.saved.clone();
        let registry = self.lua_components.registry.clone();
        let rate = config.sample_rate.unwrap_or(48_000);
        self.status_message = format!("Duplicating FX \"{label}\"…");
        let job = cx.background_spawn(async move {
            let vsts = prepare_vst_nodes(temp_chain.nodes(), &config)?;
            let components =
                crate::ui::project::effects::prepare_components(&[], &temp_chain, &registry, rate)?;
            Ok::<_, String>((vsts, components, cloned))
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok((vsts, components, node)) => {
                        let vst_ids: Vec<FxId> = vsts.keys().copied().collect();
                        let comp_ids: Vec<FxId> = components.keys().copied().collect();
                        let placement = this
                            .fx_chain(track)
                            .and_then(|c| c.find(orig_id).map(|_| FxPlacement::After(orig_id)))
                            .unwrap_or(FxPlacement::Inside(None));
                        this.vst_effects.instances.extend(vsts);
                        this.lua_components.instances.extend(components);
                        match this.edit_fx(track, FxEdit::Insert(node, placement)) {
                            Ok(()) => {
                                this.refresh_project_dirty();
                                this.commit_history_now("Duplicate FX");
                                this.status_message = format!("Duplicated FX \"{label}\"");
                            }
                            Err(err) => {
                                for id in vst_ids {
                                    this.vst_effects.instances.remove(&id);
                                }
                                for id in comp_ids {
                                    this.lua_components.instances.remove(&id);
                                }
                                this.status_message = err;
                            }
                        }
                    }
                    Err(err) => this.status_message = format!("Duplicate FX: {err}"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn prepare_duplicated_tracks_fx_async(
        &mut self,
        track_ids: Vec<TrackId>,
        cx: &mut Context<Self>,
    ) {
        let targets: Vec<(TrackId, Vec<FxNode>)> = track_ids
            .iter()
            .filter_map(|&tid| {
                let track = self.tracks.iter().find(|t| t.id == tid)?;
                self.chain_needs_vst_prepare(&track.chain)
                    .then(|| (tid, track.chain.nodes().to_vec()))
            })
            .collect();
        if targets.is_empty() {
            return;
        }
        let loading_ids: Vec<TrackId> = targets.iter().map(|(tid, _)| *tid).collect();
        for &tid in &loading_ids {
            self.fx.clones.vst_fx_loading.insert(tid);
        }
        let config = self.settings.audio.saved.clone();
        self.status_message = "Preparing duplicated VST3 FX…".into();
        let job = cx.background_spawn(async move {
            let mut ready = BTreeMap::new();
            for (_, nodes) in targets {
                ready.extend(prepare_vst_nodes(&nodes, &config)?);
            }
            Ok::<_, String>(ready)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                for &tid in &loading_ids {
                    this.fx.clones.vst_fx_loading.remove(&tid);
                }
                match result {
                    Ok(vsts) => {
                        this.vst_effects.instances.extend(vsts);
                        this.vst_effects.invalidate_racks();
                        this.sync_vst_effects();
                        this.publish_track_fx();
                        this.status_message = "Duplicated VST3 FX ready".into();
                    }
                    Err(err) => {
                        this.sync_vst_effects();
                        this.publish_track_fx();
                        this.status_message = format!("Duplicate VST3 FX: {err}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Clones a track's instrument into a brand new `InstrumentId` so a duplicated track never
    /// shares runtime instrument state with the original track. Native instruments clone
    /// synchronously; VST3 instruments queue an asynchronous load with their live preset.
    pub(in crate::ui) fn clone_instrument_for_duplicated_track(
        &mut self,
        new_track: TrackId,
        orig_inst: InstrumentId,
    ) -> Option<InstrumentId> {
        if self.is_synth_id(orig_inst) {
            let new_id = InstrumentId::fresh();
            let mut synth =
                crate::instruments::synth::Synth::from_params(self.synth_snapshot(orig_inst));
            synth.configure_audio(self.settings.audio.saved.clone());
            self.synth_instances.insert(new_id, synth);
            return Some(new_id);
        }
        if self.is_piano_id(orig_inst) {
            let new_id = InstrumentId::fresh();
            let mut state = if orig_inst == self.instrument.id() {
                self.instrument.project_state()
            } else {
                self.piano_instances
                    .get(&orig_inst)
                    .map(crate::instruments::Piano::project_state)
                    .unwrap_or_else(|| self.instrument.project_state())
            };
            state.id = new_id;
            let mut piano = crate::instruments::Piano::restore_project(&state)
                .unwrap_or_else(|_| crate::instruments::Piano::new_with_id(new_id));
            piano.configure_audio(self.settings.audio.saved.clone());
            self.piano_instances.insert(new_id, piano);
            return Some(new_id);
        }
        if self.is_sampler_id(orig_inst) {
            let new_id = InstrumentId::fresh();
            let (params, asset) = if orig_inst == self.active_sampler_id {
                (self.sampler.params.clone(), self.sampler.asset.clone())
            } else if let Some(existing) = self.sampler_instances.get(&orig_inst) {
                (existing.params.clone(), existing.asset.clone())
            } else {
                return None;
            };
            let mut sampler = crate::instruments::sampler::Sampler::default();
            sampler.params = params.clone();
            sampler.configure_audio(self.settings.audio.saved.clone());
            if let Some(asset) = asset {
                match crate::instruments::sampler::Sampler::prepare(asset.clone(), params) {
                    Ok(engine) => sampler.install(asset, engine),
                    Err(_) => sampler.asset = Some(asset),
                }
            }
            self.sampler_instances.insert(new_id, sampler);
            return Some(new_id);
        }
        if self.is_vst_id(orig_inst) {
            let src = if orig_inst == self.vst.id {
                Some(&self.vst)
            } else {
                self.vst_instances.get(&orig_inst)
            };
            if let Some(vst) = src
                && let Some(bundle) = vst.bundle.clone()
            {
                let preset = vst.editor().and_then(|editor| {
                    editor
                        .capture_project_preset()
                        .or_else(|_| editor.project_preset())
                        .ok()
                });
                self.fx
                    .clones
                    .vst_inst_clones
                    .push(PendingVstInstrumentClone {
                        track: new_track,
                        bundle,
                        class: vst.class.clone(),
                        preset,
                    });
            }
            return None;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::track_automation::AutomationLane;
    use std::collections::HashSet;

    fn sample_nested_tree(with_vst: bool) -> FxNode {
        let leaf_a = FxNode::new(
            "Filter",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.filter".into(),
                },
                parameters: BTreeMap::from([(0, 1200.0)]),
            },
        );
        let leaf_b = FxNode::new(
            if with_vst { "Ext" } else { "Echo" },
            FxKind::Effect {
                plugin_id: if with_vst {
                    TrackDevice::Vst3 {
                        class_id: "0123456789ABCDEF0123456789ABCDEF".into(),
                    }
                } else {
                    TrackDevice::Hay {
                        catalog_id: "hay.echo".into(),
                    }
                },
                parameters: BTreeMap::new(),
            },
        );
        let inner = FxNode::new(
            "Inner Parallel",
            FxKind::ParallelChain {
                branches: vec![leaf_a, leaf_b],
            },
        );
        FxNode::new(
            "Outer Serial",
            FxKind::SerialChain {
                children: vec![inner],
            },
        )
    }

    #[test]
    fn nested_fx_duplicate_allocates_completely_disjoint_ids_and_detects_vst() {
        let orig = sample_nested_tree(true);
        let dup = orig.duplicate();

        let mut orig_ids = Vec::new();
        let mut dup_ids = Vec::new();
        collect_fx_ids(&orig, &mut orig_ids);
        collect_fx_ids(&dup, &mut dup_ids);

        assert_eq!(orig_ids.len(), 4);
        assert_eq!(dup_ids.len(), 4);
        let orig_set: HashSet<FxId> = orig_ids.into_iter().collect();
        let dup_set: HashSet<FxId> = dup_ids.into_iter().collect();
        assert_eq!(orig_set.len(), 4);
        assert_eq!(dup_set.len(), 4);
        assert!(orig_set.is_disjoint(&dup_set));
        assert!(node_contains_vst(&orig));
        assert!(node_contains_vst(&dup));
        assert!(!node_contains_vst(&sample_nested_tree(false)));
    }

    #[test]
    fn remapping_duplicated_track_automation_updates_fx_ids_without_touching_source() {
        let orig_node = sample_nested_tree(false);
        let orig_leaf_id = orig_node.children().unwrap()[0].children().unwrap()[0].id;
        let orig_chain = FxChain::restore(vec![orig_node]).unwrap();
        let dup_chain = orig_chain.duplicate();
        let dup_leaf_id = dup_chain.nodes()[0].children().unwrap()[0]
            .children()
            .unwrap()[0]
            .id;
        assert_ne!(orig_leaf_id, dup_leaf_id);

        let mut source = TrackAutomation::default();
        source.volume.upsert(0.0, 0.8);
        let mut fx_lane = AutomationLane::default();
        fx_lane.upsert(1.0, 0.4);
        source.extra.insert(
            AutomationParam::FxParam {
                fx: orig_leaf_id,
                param: 0,
            },
            fx_lane,
        );

        let remapped = remap_duplicated_track_automation(&source, &orig_chain, &dup_chain);
        assert_eq!(remapped.volume.points().len(), 1);
        assert!(remapped.extra.contains_key(&AutomationParam::FxParam {
            fx: dup_leaf_id,
            param: 0,
        }));
        assert!(!remapped.extra.contains_key(&AutomationParam::FxParam {
            fx: orig_leaf_id,
            param: 0,
        }));
    }
}
