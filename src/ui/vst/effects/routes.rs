//! Publish live plans, meter banks and latency changes by stable track identity.
use super::*;
impl DawApp {
    // A trim only changes the last multiplier. Keep plug-ins, delay lines, meters
    // and current wiring alive when the published rack still matches our base.
    pub(in crate::ui) fn publish_fx_trim(&mut self, track: TrackId, id: FxId, base: u64) {
        let Some(chain) = self.fx_chain(track) else {
            return;
        };
        let Some(node) = chain.find(id).filter(|n| n.enabled) else {
            return;
        };
        let (next, linear) = (chain.revision(), node.output_gain());
        if let Some((rev, _)) = self.vst_effects.racks.get_mut(&track)
            && *rev == base
            && let Some(stage) = self
                .fx
                .levels
                .get_mut(&track)
                .and_then(|b| b.devices.get_mut(&id))
        {
            stage.set_trim(linear);
            *rev = next;
        }
    }

    pub(in crate::ui) fn sync_vst_effects(&mut self) {
        // A lookahead change belongs to local DSP. Preserve the transport and
        // recompile only the route containing the processor.
        for (id, effect) in &self.vst_effects.instances {
            if effect.editor.take_latency_change() {
                if self.master_chain.find(*id).is_some()
                    && let Some((revision, _)) = self
                        .vst_effects
                        .racks
                        .get_mut(&elevate::musical::track::MASTER_TRACK_ID)
                {
                    *revision = u64::MAX;
                } else if let Some(track) = self.tracks.iter().find(|t| t.chain.find(*id).is_some())
                    && let Some((revision, _)) = self.vst_effects.racks.get_mut(&track.id)
                {
                    *revision = u64::MAX;
                }
            }
        }
        if self
            .vst_effects
            .tuner
            .as_ref()
            .is_some_and(|tuner| !self.tracks.iter().any(|t| t.id == tuner.track))
        {
            self.set_track_tuner(None);
        }
        for track in &self.tracks {
            if self.fx.clones.is_track_pending_vst(track.id) {
                continue;
            }
            let tuner = self
                .vst_effects
                .tuner
                .as_ref()
                .filter(|tuner| tuner.track == track.id);
            if tuner.is_none() && track.chain.nodes().is_empty() && track.chain.wiring().is_none() {
                if let Some(p) = self.track_presentation.get_mut(&track.id) {
                    p.band_solo = None;
                }
                self.vst_effects.racks.remove(&track.id);
                continue;
            }
            if let Some(p) = self.track_presentation.get_mut(&track.id)
                && p.band_solo.is_some()
                && self
                    .vst_effects
                    .racks
                    .get(&track.id)
                    .is_none_or(|(rev, _)| *rev != track.chain.revision())
                && !track
                    .chain
                    .bands()
                    .iter()
                    .any(|b| Some(b.chain) == p.band_solo)
            {
                p.band_solo = None;
            }
            let solo = self
                .track_presentation
                .get(&track.id)
                .and_then(|p| p.band_solo);
            let draft = self.tejer_preview(track);
            let monitor = (solo, draft);
            let changed = self
                .vst_effects
                .band_monitors
                .get(&track.id)
                .copied()
                .unwrap_or_default()
                != monitor;
            if changed {
                if monitor == (None, None) {
                    self.vst_effects.band_monitors.remove(&track.id);
                } else {
                    self.vst_effects.band_monitors.insert(track.id, monitor);
                }
            }
            if let Some((rev, rack)) = self.vst_effects.racks.get(&track.id)
                && *rev == track.chain.revision()
            {
                if changed {
                    rack.set_band_monitor(&track.chain, solo, draft);
                }
                continue;
            }
            let rate = self
                .vst_effects
                .instances
                .iter()
                .find(|(id, _)| track.chain.find(**id).is_some())
                .map_or(0, |(_, e)| e.rate);
            self.fx
                .analyzers
                .prepare(&track.chain, &self.lua_components.instances);
            self.fx.analyzers.changed(&track.chain);
            match effects::compile_live(
                &track.chain,
                &self.vst_effects.instances,
                &self.lua_components.instances,
                &self.fx.analyzers.taps,
                rate,
            ) {
                Ok((plan, bank)) => {
                    self.fx.levels.insert(track.id, bank);
                    let plan = if let Some(tuner) = tuner {
                        effects::Plan::Serial(vec![
                            plan,
                            effects::Plan::Analyzer(tuner.tap.clone()),
                        ])
                    } else {
                        plan
                    };
                    if solo.is_some() || draft.is_some() {
                        plan.set_band_monitor(&track.chain, solo, draft);
                    }
                    if let Some((rev, rack)) = self
                        .vst_effects
                        .racks
                        .get_mut(&track.id)
                        .filter(|(_, rack)| rack.rate == rate)
                    {
                        rack.publish(plan);
                        *rev = track.chain.revision();
                    } else {
                        self.vst_effects
                            .racks
                            .insert(track.id, (track.chain.revision(), Rack::new(plan, rate)));
                    }
                }
                Err(error) => {
                    self.fx.levels.remove(&track.id);
                    self.status_message = error;
                    if let Some((rev, rack)) = self.vst_effects.racks.get_mut(&track.id) {
                        rack.publish(effects::Plan::Gain(0.));
                        *rev = track.chain.revision();
                    } else {
                        self.vst_effects.racks.insert(
                            track.id,
                            (
                                track.chain.revision(),
                                Rack::new(effects::Plan::Gain(0.), rate),
                            ),
                        );
                    }
                }
            }
        }
        // Also compile and publish the Master Bus FX chain.
        let master_id = elevate::musical::track::MASTER_TRACK_ID;
        if self.master_chain.nodes().is_empty() && self.master_chain.wiring().is_none() {
            self.vst_effects.racks.remove(&master_id);
        } else if self
            .vst_effects
            .racks
            .get(&master_id)
            .is_none_or(|(rev, _)| *rev != self.master_chain.revision())
        {
            let rate = self
                .vst_effects
                .instances
                .iter()
                .find(|(id, _)| self.master_chain.find(**id).is_some())
                .map_or(0, |(_, e)| e.rate);
            self.fx
                .analyzers
                .prepare(&self.master_chain, &self.lua_components.instances);
            self.fx.analyzers.changed(&self.master_chain);
            match effects::compile_live(
                &self.master_chain,
                &self.vst_effects.instances,
                &self.lua_components.instances,
                &self.fx.analyzers.taps,
                rate,
            ) {
                Ok((plan, bank)) => {
                    self.fx.levels.insert(master_id, bank);
                    if let Some((rev, rack)) = self
                        .vst_effects
                        .racks
                        .get_mut(&master_id)
                        .filter(|(_, rack)| rack.rate == rate)
                    {
                        rack.publish(plan);
                        *rev = self.master_chain.revision();
                    } else {
                        self.vst_effects.racks.insert(
                            master_id,
                            (self.master_chain.revision(), Rack::new(plan, rate)),
                        );
                    }
                }
                Err(error) => {
                    self.fx.levels.remove(&master_id);
                    self.status_message = format!("Master FX: {error}");
                    if let Some((rev, rack)) = self.vst_effects.racks.get_mut(&master_id) {
                        rack.publish(effects::Plan::Gain(1.));
                        *rev = self.master_chain.revision();
                    } else {
                        self.vst_effects.racks.insert(
                            master_id,
                            (
                                self.master_chain.revision(),
                                Rack::new(effects::Plan::Gain(1.), rate),
                            ),
                        );
                    }
                }
            }
        }
        self.vst_effects
            .racks
            .retain(|id, _| *id == master_id || self.tracks.iter().any(|t| t.id == *id));
        self.fx
            .levels
            .retain(|id, _| self.vst_effects.racks.contains_key(id));
        self.poll_fx_levels();
        self.vst_effects
            .band_monitors
            .retain(|id, _| self.vst_effects.racks.contains_key(id));
        if let Some(player) = &self.player {
            let mut changed = false;
            for (index, track) in self.tracks.iter().enumerate() {
                changed |= player.set_fx_rack(track.id, self.effect_rack(index));
            }
            player.set_master_fx_rack(self.master_effect_rack());
            if changed && let Err(error) = player.refresh_track_delays() {
                self.status_message = error;
            }
        }
        let piano_rack = self.piano_output_track().and_then(|i| self.effect_rack(i));
        let sampler_rack = self.sampler_track().and_then(|i| self.effect_rack(i));
        self.instrument.set_fx_rack(piano_rack);
        let piano_racks: Vec<_> = self
            .piano_instances
            .keys()
            .filter_map(|id| {
                self.tracks
                    .iter()
                    .position(|track| track.instrument == Some(*id))
                    .map(|index| (*id, self.effect_rack(index)))
            })
            .collect();
        for (id, rack) in piano_racks {
            if let Some(piano) = self.piano_instances.get_mut(&id) {
                piano.set_fx_rack(rack);
            }
        }
        self.sampler.set_fx_rack(sampler_rack);
        let sampler_racks: Vec<_> = self
            .sampler_instances
            .keys()
            .filter_map(|id| {
                self.tracks
                    .iter()
                    .position(|track| track.instrument == Some(*id))
                    .map(|index| (*id, self.effect_rack(index)))
            })
            .collect();
        for (id, rack) in sampler_racks {
            if let Some(sampler) = self.sampler_instances.get_mut(&id) {
                sampler.set_fx_rack(rack);
            }
        }
        let synth_rack = self.synth_track().and_then(|i| self.effect_rack(i));
        self.synth.set_fx_rack(synth_rack);
        let synth_racks: Vec<_> = self
            .synth_instances
            .keys()
            .filter_map(|id| {
                self.tracks
                    .iter()
                    .position(|track| track.instrument == Some(*id))
                    .map(|index| (*id, self.effect_rack(index)))
            })
            .collect();
        for (id, rack) in synth_racks {
            if let Some(synth) = self.synth_instances.get_mut(&id) {
                synth.set_fx_rack(rack);
            }
        }
        let vst_rack = self.vst_track().and_then(|i| self.effect_rack(i));
        self.vst.set_fx_rack(vst_rack);
        let racks: Vec<_> = self
            .tracks
            .iter()
            .enumerate()
            .filter_map(|(i, track)| track.instrument.map(|id| (id, i)))
            .filter(|(id, _)| self.vst_instances.contains_key(id))
            .map(|(id, i)| (id, self.effect_rack(i)))
            .collect();
        for (id, rack) in racks {
            if let Some(vst) = self.vst_instances.get_mut(&id) {
                vst.set_fx_rack(rack);
            }
        }
        // Published routes keep instances alive until the active block finishes.
        self.vst_effects.instances.retain(|id, _| {
            self.master_chain.find(*id).is_some()
                || self.tracks.iter().any(|t| t.chain.find(*id).is_some())
                || self.fx.chain_ab.values().any(|c| c.find(*id).is_some())
        });
        self.lua_components.instances.retain(|id, _| {
            self.master_chain.find(*id).is_some()
                || self.tracks.iter().any(|t| t.chain.find(*id).is_some())
                || self.fx.chain_ab.values().any(|c| c.find(*id).is_some())
        });
        for effect in self.vst_effects.instances.values() {
            if let Some(message) = effect.editor.take_message() {
                self.status_message = message;
            }
        }
        let issue = self
            .vst_effects
            .instances
            .iter()
            .find_map(|(id, fx)| fx.take_failure().then_some((*id, fx.name.as_str())))
            .or_else(|| {
                self.lua_components.instances.iter().find_map(|(id, fx)| {
                    fx.take_failure()
                        .then_some((*id, fx.descriptor().name.as_str()))
                })
            });
        if let Some((id, name)) = issue {
            let route = if self.master_chain.find(id).is_some() {
                "Master".to_owned()
            } else if let Some((n, t)) = self
                .tracks
                .iter()
                .enumerate()
                .find(|(_, t)| t.chain.find(id).is_some())
            {
                format!("{} · {}", n + 1, t.name)
            } else {
                "FX Rack".to_owned()
            };
            self.status_message = self
                .tr_fmt("safety.device_failed", &[("route", &route), ("name", name)])
                .to_string();
        }
    }
}
