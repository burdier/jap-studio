//! Validate chain changes before publishing the resulting rack.
use super::{FxEdit, FxId, FxTarget, TrackId};
use crate::ui::DawApp;

impl DawApp {
    pub(in crate::ui) fn edit_fx(&mut self, track: TrackId, edit: FxEdit) -> Result<(), String> {
        self.edit_fx_pair(track, edit, None)
    }

    pub(in crate::ui) fn edit_fx_pair(
        &mut self,
        track: TrackId,
        edit: FxEdit,
        linked: Option<(FxId, u32, f32)>,
    ) -> Result<(), String> {
        let mut chain = self
            .fx_chain(track)
            .ok_or("Track no longer exists")?
            .clone();
        if let FxEdit::Sidechain(id, Some(_)) = &edit
            && self
                .vst_effects
                .instances
                .get(id)
                .is_some_and(|fx| !fx.has_sidechain())
        {
            return Err("This VST3 has no detected sidechain input".into());
        }
        let preserve = matches!(
            edit,
            FxEdit::Toggle(_)
                | FxEdit::Parameter(..)
                | FxEdit::Rename(..)
                | FxEdit::Wiring(..)
                | FxEdit::Patch(..)
                | FxEdit::Remove(_)
                | FxEdit::BranchLevel(..)
                | FxEdit::BranchSolo(..)
                | FxEdit::SetParallel(..)
                | FxEdit::Cabinet(..)
                | FxEdit::Sidechain(..)
        );
        if let FxEdit::Duplicate(id) = &edit
            && chain.find(*id).is_some_and(super::clone::node_contains_vst)
        {
            self.fx.clones.duplicate = Some((track, *id));
            self.status_message = "Duplicating VST3 FX…".into();
            return Ok(());
        }
        let parameter_change = match &edit {
            FxEdit::Parameter(id, parameter, value) => Some((*id, *parameter, *value)),
            _ => None,
        };
        let changed_patch = matches!(edit, FxEdit::Patch(..));
        let was_duplicate = matches!(edit, FxEdit::Duplicate(_));
        let selected = chain.apply(edit)?;
        if let Some((id, parameter, value)) = linked {
            for (node, key, number) in parameter_change.into_iter().chain(linked) {
                if node != id
                    || !self.lua_components.instances.get(&id).is_some_and(|e| {
                        e.descriptor()
                            .controls
                            .iter()
                            .any(|c| c.id == key && c.accepts(number))
                    })
                {
                    return Err("Invalid linked component parameters".into());
                }
            }
            chain.apply(FxEdit::Parameter(id, parameter, value))?;
        }
        let mut component_instances = self.lua_components.instances.clone();
        if changed_patch {
            let node = selected
                .and_then(|id| chain.find(id))
                .ok_or("Missing Hay Comp")?;
            component_instances.remove(&node.id);
            self.prepare_subtree_components(node, &mut component_instances)?;
            let effect = component_instances
                .get(&node.id)
                .ok_or("Missing compressor processor")?;
            effect.set_bpm(self.timeline.tempo.bpm() as f32);
            if let Some(previous) = self.lua_components.instances.get(&node.id) {
                effect.prepare_rate(previous.sample_rate());
            }
        }
        if was_duplicate
            && let Some(new_id) = selected
            && let Some(new_node) = chain.find(new_id)
        {
            self.prepare_subtree_components(new_node, &mut component_instances)?;
        }
        if crate::audio::effects::needs_rack(&chain) {
            let rate = self
                .vst_effects
                .instances
                .iter()
                .find(|(id, _)| chain.find(**id).is_some())
                .map_or(0, |(_, e)| e.rate);
            self.fx.analyzers.prepare(&chain, &component_instances);
            crate::audio::effects::compile(
                &chain,
                &self.vst_effects.instances,
                &component_instances,
                &self.fx.analyzers.taps,
                rate,
            )?;
        } else {
            elevate::devices::fx_gain::compile(&chain)?;
        }
        for (id, parameter, value) in parameter_change.into_iter().chain(linked) {
            if let Some(effect) = component_instances.get(&id) {
                effect.set(parameter, value)?;
            }
        }
        self.lua_components.instances = component_instances;
        let is_crossover = matches!(
            selected.and_then(|id| chain.find(id)).map(|n| &n.kind),
            Some(elevate::musical::fx::FxKind::Crossover { .. })
        );
        *self.fx_chain_mut(track).ok_or("Track no longer exists")? = chain;
        self.track_revision = self.track_revision.wrapping_add(1);
        if !preserve {
            self.fx.select_request = Some(FxTarget {
                track,
                node: selected,
            });
        }
        if !preserve && !is_crossover {
            self.show_fx();
        }
        self.sync_vst_effects();
        self.lua_components
            .patches
            .retain(|key, _| self.lua_components.instances.contains_key(key));
        self.publish_track_fx();
        let owner_name = self.fx_owner_name(track).unwrap_or("Master").to_owned();
        self.status_message = format!("FX · {owner_name}");
        Ok(())
    }
}
