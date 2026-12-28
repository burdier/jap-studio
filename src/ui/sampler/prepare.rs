//! Coalesce edits by instrument. Focus can change while a WAV or SFZ is being prepared.
use crate::{instruments::sampler::Sampler, ui::DawApp};
use elevate::devices::sampler::{self, SamplerParams};
use gpui::{AppContext, Context};
use std::sync::Arc;

impl DawApp {
    pub(super) fn set_loaded_range(params: &mut SamplerParams, root: Option<(u8, i32)>) {
        if params.chop.is_some() {
            params.set(sampler::START, 0.);
            params.set(sampler::END, 100.);
            params.set(sampler::LOOP_START, 0.);
            params.set(sampler::LOOP_END, 100.);
            params
                .chop
                .as_mut()
                .unwrap()
                .replace((1..8).map(|i| i as f32 * 12.5));
        }
        if let Some((note, cents)) = root {
            params.set(sampler::ROOT, f32::from(note));
            params.set(sampler::TUNE, -(cents as f32) / 100.0);
            params.keytrack = true;
        }
        params.sync_chop();
    }

    pub(in crate::ui) fn prepare_sampler(&mut self, cx: &mut Context<Self>) {
        let id = self.active_sampler_id;
        if !self.sampler_ui.pending.contains(&id) {
            self.sampler_ui.pending.push_back(id);
        }
        self.prepare_next_sampler(cx);
    }

    pub(super) fn prepare_next_sampler(&mut self, cx: &mut Context<Self>) {
        if self.sampler_ui.busy {
            return;
        }
        while let Some(id) = self.sampler_ui.pending.pop_front() {
            if !self.tracks.iter().any(|t| t.instrument == Some(id)) {
                continue;
            }
            let Ok(snapshot) = self.sampler_snapshot(id) else {
                continue;
            };
            let config = snapshot.params.region_config();
            let asset = snapshot.asset.clone();
            self.sampler_ui.busy = true;
            let work = cx
                .background_spawn(async move { Sampler::prepare(snapshot.asset, snapshot.params) });
            self.sampler_ui.task = Some(cx.spawn(async move |this, cx| {
                let result = work.await;
                let _ = this.update(cx, |this, cx| {
                    this.sampler_ui.busy = false;
                    this.sampler_ui.task = None;
                    let current = this.tracks.iter().any(|t| t.instrument == Some(id))
                        && !this.sampler_ui.pending.contains(&id)
                        && this.sampler_snapshot(id).is_ok_and(|s| {
                            Arc::ptr_eq(&s.asset, &asset) && s.params.region_config() == config
                        });
                    if current {
                        match result {
                            Ok(engine) => {
                                if id == this.active_sampler_id {
                                    this.sampler.install(asset, engine);
                                } else if let Some(sampler) = this.sampler_instances.get_mut(&id) {
                                    sampler.install(asset, engine);
                                }
                                this.track_revision = this.track_revision.wrapping_add(1);
                                if this.player.is_some() || this.file_playback.is_some() {
                                    this.publish_routing_edit();
                                    this.status_message =
                                        "Sampler updated · playback continues".into();
                                } else {
                                    this.status_message = "Sampler updated · play to listen".into();
                                }
                            }
                            Err(e) => this.status_message = e,
                        }
                    }
                    this.prepare_next_sampler(cx);
                    cx.notify();
                });
            }));
            break;
        }
    }
}
