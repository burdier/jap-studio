//! FX Chain presets (.haychain), instant A/B compare, and cross-track drag/copy.
use crate::ui::{DawApp, fx::FxTarget};
use elevate::musical::{
    fx::{FxChain, FxEdit, FxId, FxPlacement},
    track::TrackId,
};
use gpui::{AppContext, Context};
use std::path::PathBuf;

impl DawApp {
    pub(in crate::ui) fn fx_ab_state(&self, track_id: TrackId) -> (bool, bool) {
        let is_b = self.fx.active_ab.get(&track_id).copied().unwrap_or(false);
        let has_b = self.fx.chain_ab.contains_key(&track_id);
        (is_b, has_b)
    }

    pub(in crate::ui) fn copy_fx_to_ab(&mut self, track_id: TrackId) {
        let Some(mut snapshot) = self.capture_live_fx_chain(track_id) else {
            return;
        };
        snapshot = snapshot.duplicate();
        if let Err(err) = self.prepare_chain_components_sync(&snapshot) {
            self.status_message = format!("FX A/B: {err}");
            return;
        }
        self.fx.chain_ab.insert(track_id, snapshot);
        let name = self.fx_owner_name(track_id).unwrap_or("Master");
        self.status_message = format!("FX {name} · slot B updated from active chain");
    }

    pub(in crate::ui) fn toggle_fx_ab(&mut self, track_id: TrackId, cx: &mut Context<Self>) {
        let Some(current_captured) = self.capture_live_fx_chain(track_id) else {
            return;
        };
        let alt_chain = match self.fx.chain_ab.remove(&track_id) {
            Some(existing) => existing,
            None => current_captured.duplicate(),
        };
        let needs_vst = self.chain_needs_vst_prepare(&alt_chain);
        if needs_vst {
            let config = self.settings.audio.saved.clone();
            let registry = self.lua_components.registry.clone();
            let rate = config.sample_rate.unwrap_or(48_000);
            let target_chain = alt_chain.clone();
            self.fx.chain_ab.insert(track_id, alt_chain);
            self.status_message = "Preparing FX A/B VST3 state…".into();
            let job = cx.background_spawn(async move {
                let vsts =
                    crate::ui::project::effects::prepare(&[], &[], &target_chain, None, &config)?;
                let components = crate::ui::project::effects::prepare_components(
                    &[],
                    &target_chain,
                    &registry,
                    rate,
                )?;
                Ok::<_, String>((vsts, components))
            });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok((vsts, components)) => {
                            this.vst_effects.instances.extend(vsts);
                            this.lua_components.instances.extend(components);
                            let Some(ready_alt) = this.fx.chain_ab.remove(&track_id) else {
                                return;
                            };
                            this.swap_fx_chain_with_alt(track_id, current_captured, ready_alt);
                        }
                        Err(err) => {
                            this.status_message = format!("FX A/B: {err}");
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        if let Err(err) = self.prepare_chain_components_sync(&alt_chain) {
            self.fx.chain_ab.insert(track_id, alt_chain);
            self.status_message = format!("FX A/B: {err}");
            return;
        }
        self.swap_fx_chain_with_alt(track_id, current_captured, alt_chain);
    }

    pub(in crate::ui) fn transfer_fx_node(
        &mut self,
        src_track: TrackId,
        node_id: FxId,
        dst_track: TrackId,
        copy: bool,
        cx: &mut Context<Self>,
    ) {
        if (src_track == dst_track && !copy) || self.fx_chain(dst_track).is_none() {
            return;
        }
        let Some(src_snapshot) = self.capture_live_fx_chain(src_track) else {
            return;
        };
        let Some(src_node) = src_snapshot.find(node_id).cloned() else {
            return;
        };
        let dst_name = self.fx_owner_name(dst_track).unwrap_or("Master").to_owned();
        if !copy {
            // Preserve live FX node IDs and VST3/Lua runtime instances across the entire subtree.
            let mut moved_ids = Vec::new();
            super::clone::collect_fx_ids(&src_node, &mut moved_ids);
            let mut preserved_vsts = Vec::new();
            let mut preserved_luas = Vec::new();
            for id in &moved_ids {
                if let Some(v) = self.vst_effects.instances.remove(id) {
                    preserved_vsts.push((*id, v));
                }
                if let Some(c) = self.lua_components.instances.remove(id) {
                    preserved_luas.push((*id, c));
                }
            }
            if let Err(err) = self.edit_fx(src_track, FxEdit::Remove(node_id)) {
                self.vst_effects.instances.extend(preserved_vsts);
                self.lua_components.instances.extend(preserved_luas);
                self.status_message = err;
                return;
            }
            self.vst_effects.instances.extend(preserved_vsts);
            self.lua_components.instances.extend(preserved_luas);
            let node_label = src_node.name.clone();
            if let Err(err) = self.edit_fx(
                dst_track,
                FxEdit::Insert(src_node, FxPlacement::Inside(None)),
            ) {
                self.sync_vst_effects();
                self.status_message = err;
                return;
            }
            self.focus_fx_owner(dst_track, node_id);
            self.refresh_project_dirty();
            self.status_message = format!("Moved FX \"{node_label}\" → {dst_name}");
            return;
        }

        let cloned = src_node.duplicate();
        let node_label = cloned.name.clone();
        let temp_chain = match FxChain::restore(vec![cloned.clone()]) {
            Ok(c) => c,
            Err(err) => {
                self.status_message = err;
                return;
            }
        };
        if self.chain_needs_vst_prepare(&temp_chain) {
            let config = self.settings.audio.saved.clone();
            let registry = self.lua_components.registry.clone();
            let rate = config.sample_rate.unwrap_or(48_000);
            self.status_message = format!("Copying FX \"{node_label}\" → {dst_name}…");
            let job = cx.background_spawn(async move {
                let vsts = super::clone::prepare_vst_nodes(temp_chain.nodes(), &config)?;
                let components = crate::ui::project::effects::prepare_components(
                    &[],
                    &temp_chain,
                    &registry,
                    rate,
                )?;
                Ok::<_, String>((vsts, components, cloned))
            });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok((vsts, components, node)) => {
                            let new_id = node.id;
                            this.vst_effects.instances.extend(vsts);
                            this.lua_components.instances.extend(components);
                            if let Err(err) = this
                                .edit_fx(dst_track, FxEdit::Insert(node, FxPlacement::Inside(None)))
                            {
                                this.status_message = err;
                            } else {
                                this.focus_fx_owner(dst_track, new_id);
                                this.refresh_project_dirty();
                                this.status_message =
                                    format!("Copied FX \"{node_label}\" → {dst_name}");
                            }
                        }
                        Err(err) => this.status_message = format!("Copy FX: {err}"),
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        if let Err(err) = self.prepare_chain_components_sync(&temp_chain) {
            self.status_message = format!("Copy FX: {err}");
            return;
        }
        let new_id = cloned.id;
        if let Err(err) = self.edit_fx(dst_track, FxEdit::Insert(cloned, FxPlacement::Inside(None)))
        {
            self.status_message = err;
            return;
        }
        self.focus_fx_owner(dst_track, new_id);
        self.refresh_project_dirty();
        self.status_message = format!("Copied FX \"{node_label}\" → {dst_name}");
    }

    pub(in crate::ui) fn save_fx_chain_preset_dialog(
        &mut self,
        track_id: TrackId,
        cx: &mut Context<Self>,
    ) {
        let Some(chain) = self.capture_live_fx_chain(track_id) else {
            return;
        };
        if chain.nodes().is_empty() {
            self.status_message = "Add at least one effect before saving a .haychain preset".into();
            return;
        }
        let bytes = match elevate::project::encode_chain_preset(&chain) {
            Ok(b) => b,
            Err(err) => {
                self.status_message = format!("Save FX preset: {err}");
                return;
            }
        };
        let dir = fx_presets_dir();
        let _ = std::fs::create_dir_all(&dir);
        let owner = self.fx_owner_name(track_id).unwrap_or("Master");
        let clean: String = owner
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .take(32)
            .collect();
        let suggested = format!("{clean}.haychain");
        let prompt = cx.prompt_for_new_path(&dir, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(mut path))) => {
                        if path.extension().is_none() {
                            path.set_extension("haychain");
                        }
                        match std::fs::write(&path, &bytes) {
                            Ok(()) => {
                                this.explorer
                                    .view
                                    .update(cx, |view, cx| view.refresh_presets(cx));
                                let name = path
                                    .file_stem()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_else(|| path.display().to_string());
                                this.status_message = format!("FX preset \"{name}\" saved");
                            }
                            Err(err) => {
                                this.status_message = format!("Save FX preset: {err}");
                            }
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open FX preset save dialog".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(in crate::ui) fn load_fx_chain_preset_dialog(
        &mut self,
        track_id: TrackId,
        cx: &mut Context<Self>,
    ) {
        let prompt = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load FX Chain (.haychain)".into()),
        });
        cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.load_fx_chain_preset_from_path(track_id, path, cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open FX preset picker".into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn load_fx_chain_preset_from_path(
        &mut self,
        track_id: TrackId,
        path: &std::path::Path,
        cx: &mut Context<Self>,
    ) {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(err) => {
                self.status_message = format!("Load FX preset: {err}");
                return;
            }
        };
        let chain = match elevate::project::decode_chain_preset(&bytes) {
            Ok(c) => c,
            Err(err) => {
                self.status_message = format!("Load FX preset: {err}");
                return;
            }
        };
        let preset_name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Preset".into());
        let config = self.settings.audio.saved.clone();
        let registry = self.lua_components.registry.clone();
        let rate = config.sample_rate.unwrap_or(48_000);
        if self.chain_needs_vst_prepare(&chain) {
            self.status_message = format!("Loading FX preset \"{preset_name}\"…");
            let job = cx.background_spawn(async move {
                let vsts = crate::ui::project::effects::prepare(&[], &[], &chain, None, &config)?;
                let components =
                    crate::ui::project::effects::prepare_components(&[], &chain, &registry, rate)?;
                Ok::<_, String>((vsts, components, chain))
            });
            cx.spawn(async move |this, cx| {
                let result = job.await;
                let _ = this.update(cx, |this, cx| {
                    match result {
                        Ok((vsts, components, chain)) => {
                            this.vst_effects.instances.extend(vsts);
                            this.lua_components.instances.extend(components);
                            this.install_loaded_fx_chain(track_id, chain, &preset_name);
                        }
                        Err(err) => this.status_message = format!("Load FX preset: {err}"),
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        if let Err(err) = self.prepare_chain_components_sync(&chain) {
            self.status_message = format!("Load FX preset: {err}");
            return;
        }
        self.install_loaded_fx_chain(track_id, chain, &preset_name);
    }

    pub(super) fn install_loaded_fx_chain(
        &mut self,
        track_id: TrackId,
        chain: FxChain,
        preset_name: &str,
    ) {
        let Some(slot) = self.fx_chain_mut(track_id) else {
            return;
        };
        let wired = chain.wiring().is_some();
        *slot = chain;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.fx.rack_container = None;
        self.fx.current = Some(FxTarget {
            track: track_id,
            node: None,
        });
        self.sync_vst_effects();
        self.publish_track_fx();
        self.refresh_project_dirty();
        let owner = self.fx_owner_name(track_id).unwrap_or("Master");
        self.status_message = format!("Loaded \"{preset_name}\" → {owner}");
        // A preset replaces the entire rack, including any pending cable edits.
        if wired {
            self.port_action(track_id, super::wires::Action::Open);
        } else if self.fx.ports.as_ref().is_some_and(|e| e.track == track_id) {
            self.fx.ports = None;
        }
    }

    fn swap_fx_chain_with_alt(&mut self, track_id: TrackId, current: FxChain, alt: FxChain) {
        let Some(slot) = self.fx_chain_mut(track_id) else {
            return;
        };
        *slot = alt;
        self.fx.chain_ab.insert(track_id, current);
        let next_b = !self.fx.active_ab.get(&track_id).copied().unwrap_or(false);
        self.fx.active_ab.insert(track_id, next_b);
        self.track_revision = self.track_revision.wrapping_add(1);
        self.fx.rack_container = None;
        self.sync_vst_effects();
        self.publish_track_fx();
        self.refresh_project_dirty();
        let owner = self.fx_owner_name(track_id).unwrap_or("Master");
        let slot_label = if next_b { "B" } else { "A" };
        self.status_message = format!("FX {owner} · active slot [{slot_label}]");
    }

    pub(in crate::ui) fn capture_live_fx_chain(&self, track_id: TrackId) -> Option<FxChain> {
        let mut chain = self.fx_chain(track_id)?.clone();
        for (id, effect) in &self.vst_effects.instances {
            if chain.find(*id).is_some()
                && let Ok(preset) = effect
                    .editor
                    .capture_project_preset()
                    .or_else(|_| effect.editor.project_preset())
            {
                chain.set_vst_preset(*id, preset);
            }
        }
        Some(chain)
    }

    pub(in crate::ui) fn prepare_chain_components_sync(
        &mut self,
        chain: &FxChain,
    ) -> Result<(), String> {
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        let components = crate::ui::project::effects::prepare_components(
            &[],
            chain,
            &self.lua_components.registry,
            rate,
        )?;
        self.lua_components.instances.extend(components);
        Ok(())
    }

    pub(in crate::ui) fn chain_needs_vst_prepare(&self, chain: &FxChain) -> bool {
        fn missing_vst(
            nodes: &[elevate::musical::fx::FxNode],
            instances: &std::collections::BTreeMap<
                FxId,
                std::sync::Arc<crate::audio::effects::Effect>,
            >,
        ) -> bool {
            nodes.iter().any(|n| {
                matches!(
                    n.kind,
                    elevate::musical::fx::FxKind::Effect {
                        plugin_id: elevate::musical::track::TrackDevice::Vst3 { .. },
                        ..
                    }
                ) && !instances.contains_key(&n.id)
                    || n.children().is_some_and(|c| missing_vst(c, instances))
            })
        }
        missing_vst(chain.nodes(), &self.vst_effects.instances)
    }

    fn focus_fx_owner(&mut self, track_id: TrackId, node_id: FxId) {
        self.fx.rack_container = None;
        if track_id == elevate::musical::track::MASTER_TRACK_ID {
            self.fx.master_focus = true;
        } else if let Some(index) = self.tracks.iter().position(|t| t.id == track_id) {
            self.fx.master_focus = false;
            self.select_track(index, false, false);
        }
        self.fx.current = Some(FxTarget {
            track: track_id,
            node: Some(node_id),
        });
        self.fx.select_request = self.fx.current;
    }
}

pub(super) fn fx_presets_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("hay-daw")
        .join("fx-chains")
}
