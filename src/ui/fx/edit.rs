//! Validate chain changes before publishing the resulting rack.
use super::{FxChain, FxEdit, FxId, FxTarget, TrackId};
use crate::ui::DawApp;
use elevate::musical::fx::FxPlacement;
use std::{collections::BTreeMap, sync::Arc};

impl DawApp {
    pub(in crate::ui) fn edit_fx(&mut self, track: TrackId, edit: FxEdit) -> Result<(), String> {
        // A saved revision must always be able to represent its style.
        // Downgrading Glue recalls Peak in the same project edit.
        let mut linked = None;
        if let FxEdit::Parameter(id, key, value) = &edit
            && matches!(*key, 7 | elevate::scripting::audio_components::SOUND)
            && self
                .lua_components
                .instances
                .get(id)
                .is_some_and(|fx| fx.descriptor().id == "hay.fx.compressor")
            && let Some(node) = self.fx_chain(track).and_then(|chain| chain.find(*id))
            && let elevate::musical::fx::FxKind::Effect { parameters, .. } = &node.kind
        {
            let version = elevate::scripting::audio_components::SOUND;
            if *key == version && *value < 3. && parameters.get(&7) == Some(&4.) {
                linked = Some((*id, 7, 0.));
            } else if *key == 7
                && *value == 4.
                && parameters.get(&version).copied().unwrap_or(0.) < 3.
            {
                return Err("Glue requires Hay Comp V4".into());
            }
        }
        self.edit_fx_pair(track, edit, linked)?;
        if let Some((id, _, _)) = linked {
            self.fx.active_device_preset.remove(&id);
        }
        Ok(())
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
                | FxEdit::OutputTrim(..)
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
        let latency_edit = parameter_change
            .into_iter()
            .chain(linked)
            .find(|(id, key, _)| {
                self.lua_components
                    .instances
                    .get(id)
                    .is_some_and(|fx| fx.latency_control(*key))
            });
        if latency_edit.is_some() && (self.transport_active() || self.is_any_recording()) {
            return Err("Stop playback before changing lookahead or processing latency".into());
        }
        let trim_change = match &edit {
            FxEdit::OutputTrim(id, _) if linked.is_none() => Some((*id, chain.revision())),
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
        if changed_patch || latency_edit.is_some() {
            // Validate against the new delay before publishing either the instance
            // or its compensating branches. A failed edit leaves the live rack intact.
            let node = latency_edit
                .map(|edit| edit.0)
                .or(selected)
                .and_then(|id| chain.find(id))
                .ok_or("Missing rack device")?;
            component_instances.remove(&node.id);
            self.prepare_subtree_components(node, &mut component_instances)?;
            let effect = component_instances
                .get(&node.id)
                .ok_or("Missing device processor")?;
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
        self.validate_fx_rack(&chain, &component_instances)?;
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
        if let Some((id, base)) = trim_change {
            self.publish_fx_trim(track, id, base);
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

    fn validate_fx_rack(
        &mut self,
        chain: &FxChain,
        component_instances: &BTreeMap<FxId, Arc<crate::audio::effects::ComponentEffect>>,
    ) -> Result<(), String> {
        if crate::audio::effects::needs_rack(chain) {
            let rate = self
                .vst_effects
                .instances
                .iter()
                .find(|(id, _)| chain.find(**id).is_some())
                .map_or(0, |(_, e)| e.rate);
            self.fx.analyzers.prepare(chain, component_instances);
            crate::audio::effects::compile(
                chain,
                &self.vst_effects.instances,
                component_instances,
                &self.fx.analyzers.taps,
                rate,
            )?;
        } else {
            elevate::devices::fx_gain::compile(chain)?;
        }
        Ok(())
    }

    pub(super) fn move_fx_between_tracks(
        &mut self,
        from: TrackId,
        to: TrackId,
        node: FxId,
        source: FxChain,
    ) -> Result<(), String> {
        if from == to || self.fx_chain(from).is_none() {
            return Err("Invalid FX source".into());
        }
        let target = self.fx_chain(to).ok_or("Track no longer exists")?;
        let (source, target) = plan_transfer(source, target, node)?;
        // Both live chains must stay intact even if the destination fails
        // to compile. Never remove live plug-ins just to move their IDs.
        let components = self.lua_components.instances.clone();
        self.validate_fx_rack(&source, &components)?;
        self.validate_fx_rack(&target, &components)?;
        // Both owners were resolved above. No track edits or suspension
        // points between validation and publishing the two changes together.
        *self.fx_chain_mut(from).ok_or("Track no longer exists")? = source;
        *self.fx_chain_mut(to).ok_or("Track no longer exists")? = target;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.sync_vst_effects();
        self.publish_track_fx();
        Ok(())
    }
}

fn plan_transfer(
    mut source: FxChain,
    destination: &FxChain,
    id: FxId,
) -> Result<(FxChain, FxChain), String> {
    let node = source.find(id).ok_or("Nonexistent FX")?.clone();
    let mut target = destination.clone();
    target.apply(FxEdit::Insert(node, FxPlacement::Inside(None)))?;
    source.apply(FxEdit::Remove(id))?;
    Ok((source, target))
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::fx::{
        FxKind, FxNode,
        wiring::{MAX_NODES, Wiring},
    };

    fn container() -> FxNode {
        FxNode::new("Room", FxKind::SerialChain { children: vec![] })
    }

    #[test]
    fn a_full_wired_destination_rejects_the_move_without_losing_the_source() {
        let mut node = container();
        node.output_db10 = -42;
        let source = FxChain::restore(vec![node.clone()]).unwrap();
        let mut full = FxChain::restore((0..MAX_NODES).map(|_| container()).collect()).unwrap();
        full.apply(FxEdit::Wiring(Some(Wiring::serial(&vec![
            (2, 2);
            MAX_NODES
        ]))))
        .unwrap();
        let original = full.clone();
        assert_eq!(
            plan_transfer(source.clone(), &full, node.id).unwrap_err(),
            "ports.limit"
        );
        assert_eq!(full, original);
        let (empty, moved) = plan_transfer(source, &FxChain::new(), node.id).unwrap();
        assert!(empty.nodes().is_empty());
        assert_eq!(moved.find(node.id), Some(&node));
    }

    #[test]
    fn switching_equally_edited_slots_refreshes_the_live_rack() {
        let mut live = FxChain::restore(vec![container()]).unwrap();
        let mut alt = live.duplicate();
        let a = live.nodes()[0].id;
        let b = alt.nodes()[0].id;
        live.apply(FxEdit::OutputTrim(a, -10)).unwrap();
        alt.apply(FxEdit::OutputTrim(b, -150)).unwrap();
        let prev = live.clone();
        let mut published = live.revision();
        assert_eq!(alt.revision(), published);
        for (next, id, trim) in [(alt, b, -150), (prev, a, -10)] {
            live.replace_with(next);
            assert_ne!(live.revision(), published);
            assert_eq!(live.find(id).unwrap().output_db10, trim);
            published = live.revision();
        }
    }
}
