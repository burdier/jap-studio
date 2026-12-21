//! Reconcile each restored graph before the next rack publication.
use super::*;

impl DawApp {
    pub(in crate::ui) fn sync_lua_component_instances(&mut self) {
        fn collect<'a>(nodes: &'a [FxNode], out: &mut Vec<&'a FxNode>) {
            for n in nodes {
                if matches!(
                    n.kind,
                    FxKind::Effect {
                        plugin_id: TrackDevice::Hay { .. },
                        ..
                    }
                ) {
                    out.push(n);
                }
                if let Some(children) = n.children() {
                    collect(children, out);
                }
            }
        }
        let mut nodes = vec![];
        for track in &self.tracks {
            collect(track.chain.nodes(), &mut nodes);
        }
        collect(self.master_chain.nodes(), &mut nodes);
        self.lua_components.patches.clear();
        let rate = self.settings.audio.saved.sample_rate.unwrap_or(48_000);
        let mut ready = BTreeMap::new();
        for n in nodes {
            let FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                parameters,
            } = &n.kind
            else {
                continue;
            };
            let Some(base) = self.lua_components.registry.get(catalog_id) else {
                continue;
            };
            let instance = match self.lua_components.instances.get(&n.id) {
                Some(old) if old.descriptor().id == *catalog_id && old.patch == n.dsp_patch => {
                    old.clone()
                }
                _ => {
                    match ComponentEffect::prepare_patch(base.clone(), rate, n.dsp_patch.as_deref())
                    {
                        Ok(instance) => instance,
                        Err(e) => {
                            self.status_message = e;
                            continue;
                        }
                    }
                }
            };
            instance.set_bpm(self.timeline.tempo.bpm() as f32);
            for (&param, &value) in parameters {
                let _ = instance.set(param, value);
            }
            ready.insert(n.id, instance);
        }
        self.lua_components.instances = ready;
    }
}
