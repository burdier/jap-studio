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
            params.set(sampler::CLASSIC_START, 0.);
            params.set(sampler::CLASSIC_LENGTH, 100.);
            let c = params.chop.as_mut().unwrap();
            c.legacy_envelope = false;
            // A replacement source has its own transients. Never pin the
            // outgoing file's hand edits, or the initial eight placeholders.
            let by = c.by;
            c.replace([]);
            c.by = by;
            if by == sampler::chop::SliceBy::Region {
                c.replace_regions(0., 100., c.regions as usize);
            }
        }
        if let Some((note, cents)) = root {
            params.set(sampler::ROOT, f32::from(note));
            params.set(sampler::TUNE, -(cents as f32) / 100.0);
            params.keytrack = true;
        }
        params.sync_chop();
    }

    // Worker only. The UI merges these marks with edits made while decoding.
    pub(super) fn map_loaded_sample(
        params: &mut SamplerParams,
        asset: &crate::audio::sampler::SampleAsset,
        bpm: f64,
    ) {
        use sampler::chop::{Page, SliceBy};
        let Some(mut map) = params.chop else {
            return;
        };
        match map.by {
            SliceBy::Transient => {
                let mut probe = params.clone();
                probe.chop.as_mut().unwrap().page = Page::Slice;
                map.replace_transients(crate::audio::sampler::transient_cuts(asset, &probe));
            }
            SliceBy::Beat => {
                // A longer replacement loop may need a coarser beat grid.
                let requested = map.division;
                let step = 6000. / bpm / asset.file.duration();
                let fits = std::iter::once(requested)
                    .chain(
                        super::chop_view::DIVISIONS
                            .iter()
                            .map(|&(_, beats)| beats)
                            .filter(|&beats| beats > requested),
                    )
                    .find(|&beats| map.replace_beats(0., 100., (f64::from(beats) * step) as f32));
                if let Some(beats) = fits {
                    map.division = beats;
                } else {
                    map.replace_regions(0., 100., sampler::chop::LIMIT);
                }
            }
            _ => {}
        }
        params.chop = Some(map);
    }

    pub(in crate::ui) fn prepare_sampler(&mut self, cx: &mut Context<Self>) {
        self.prepare_sampler_id(self.active_sampler_id, cx);
    }

    pub(super) fn prepare_sampler_id(
        &mut self,
        id: elevate::musical::model::InstrumentId,
        cx: &mut Context<Self>,
    ) {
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
