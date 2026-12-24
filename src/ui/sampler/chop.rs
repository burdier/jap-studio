//! Hay Chop operations. A separate instance uses the existing sampler player,
//! controller and snapshot, so live playing, projects and bounces share the map.
use crate::{
    audio::{sample_warp, sampler::SfizzEngine},
    instruments::sampler::{SampleAsset, Sampler},
    ui::DawApp,
};
use elevate::{
    devices::sampler::{
        END, START, SamplerParams,
        chop::{FIRST_KEY, LIMIT, Page},
    },
    musical::{model::InstrumentId, track::TrackEdit},
};
use gpui::{AppContext, Context};
use std::sync::Arc;
#[derive(Clone, Copy)]
pub(super) enum Action {
    Page(Page),
    Gate(bool),
    Loop,
    Snap,
    Reverse,
    Regions(usize),
    Beats(f64),
    Hits,
    Clear,
    Full,
}
impl DawApp {
    pub(in crate::ui) fn is_chop_id(&self, id: InstrumentId) -> bool {
        if id == self.active_sampler_id {
            self.sampler.params.chop.is_some()
        } else {
            self.sampler_instances
                .get(&id)
                .is_some_and(|s| s.params.chop.is_some())
        }
    }
    /// Drops address the instrument under the pointer, even with another track selected.
    pub(in crate::ui) fn drop_on_sampler(
        &mut self,
        track: elevate::musical::track::TrackId,
        instrument: InstrumentId,
        path: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        if !self
            .tracks
            .iter()
            .any(|t| t.id == track && t.instrument == Some(instrument))
            || !self.is_sampler_id(instrument)
        {
            return;
        }
        if self.is_track_frozen(track) {
            self.status_message = self.tr("start.frozen").into();
            cx.notify();
            return;
        }
        if elevate::explorer::EntryKind::for_file(&path) != elevate::explorer::EntryKind::Audio {
            self.status_message = self.tr("start.audio").into();
            cx.notify();
            return;
        }
        self.activate_sampler(instrument);
        self.open_track_instrument(track);
        self.sync_midi_focus();
        self.load_sample_into(track, instrument, path, None, cx);
        cx.notify();
    }

    pub(in crate::ui) fn new_chop_from_file(
        &mut self,
        path: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        if elevate::explorer::EntryKind::for_file(&path) != elevate::explorer::EntryKind::Audio {
            self.status_message = self.tr("start.audio").into();
            cx.notify();
            return;
        }
        if self.import_task.is_some() {
            self.status_message = self.tr("start.busy").into();
            cx.notify();
            return;
        }
        let name = format!(
            "Hay Chop · {}",
            path.file_stem().unwrap_or_default().to_string_lossy()
        );
        let work = cx.background_spawn(async move {
            let asset = SampleAsset::load(&path)?;
            let params = SamplerParams::new_chop();
            let engine = Sampler::prepare(asset.clone(), params.clone())?;
            Ok::<_, String>((asset, params, engine))
        });
        self.status_message = format!("{}…", name);
        self.import_task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.import_task = None;
                cx.notify();
                let (asset, params, engine) = match result {
                    Ok(voice) => voice,
                    Err(err) => {
                        this.status_message = err;
                        return;
                    }
                };
                this.commit_history_now("");
                let before = this.tracks.len();
                this.insert_audio_track_at_end();
                if this.tracks.len() != before + 1 {
                    return;
                }
                let i = this.cursor_row;
                let id = InstrumentId::fresh();
                this.tracks[i].name = name.clone().into();
                this.install_chop_track(i, id, asset, params, engine);
                this.activate_sampler(id);
                this.track_revision = this.track_revision.wrapping_add(1);
                this.open_track_instrument(this.tracks[i].id);
                this.publish_routing_edit();
                this.sync_midi_focus();
                this.commit_history_now(name.clone());
                this.status_message = name;
            });
        }));
    }
    pub(in crate::ui) fn insert_chop(&mut self) {
        let n = self.tracks.len();
        self.edit_track_structure(TrackEdit::Insert);
        if self.tracks.len() > n {
            self.tracks[self.cursor_row].name = "Hay Chop".into();
            self.add_chop(self.cursor_row);
        }
    }
    pub(in crate::ui) fn add_chop(&mut self, index: usize) {
        self.add_sampler_kind(index, true);
    }
    /// Install a prepared voice without changing focus or publishing a partial batch.
    pub(in crate::ui) fn install_chop_track(
        &mut self,
        track: usize,
        id: InstrumentId,
        asset: Arc<SampleAsset>,
        params: SamplerParams,
        engine: SfizzEngine,
    ) {
        let mut sampler = Sampler::default();
        sampler.configure_audio(self.settings.audio.saved.clone());
        sampler.params = params;
        sampler.install(asset, engine);
        self.sampler_instances.insert(id, sampler);
        self.tracks[track].kind = elevate::musical::track::TrackKind::Synth;
        self.tracks[track].instrument = Some(id);
    }

    pub(super) fn play_chop(&mut self, index: usize) {
        self.select_drum_pad(index);
        let key = FIRST_KEY + index as u8;
        self.release_mouse_note();
        self.sampler.mouse = Some(key);
        self.follow_played_key(false, key);
        self.sample_note_on(key, 110);
    }
    pub(super) fn apply_chop(&mut self, cx: &mut Context<Self>) {
        self.sampler.params.sync_chop();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.prepare_sampler(cx);
        cx.notify();
    }
    pub(super) fn chop_action(&mut self, action: Action, cx: &mut Context<Self>) {
        use Action::*;
        let p = &mut self.sampler.params;
        let (start, end) = (p.get(START), p.get(END));
        let Some(c) = p.chop.as_mut() else {
            return;
        };
        match action {
            Page(page) => c.page = page,
            Gate(g) => c.gate = g,
            Snap => c.snap = !c.snap,
            Loop => p.looped = !p.looped,
            Reverse => p.reverse = !p.reverse,
            Full => {
                p.set(START, 0.);
                p.set(END, 100.);
                self.sampler_ui.wave_zoom = None;
            }
            Clear => c.replace([]),
            Regions(n) => c.replace((1..n).map(|i| start + (end - start) * i as f32 / n as f32)),
            Beats(beats) => {
                let Some(asset) = &self.sampler.asset else {
                    return;
                };
                let step =
                    (beats * 60. / self.timeline.tempo.bpm() / asset.file.duration() * 100.) as f32;
                if (end - start) > LIMIT as f32 * step + 0.0001 {
                    self.status_message =
                        "More than 32 slices · trim the range or pick a longer beat".into();
                    cx.notify();
                    return;
                }
                c.replace(
                    (1..LIMIT)
                        .map(|i| start + step * i as f32)
                        .take_while(|v| *v < end - 0.0001),
                );
            }
            Hits => {
                if self.sampler_ui.busy {
                    return;
                }
                let Some(asset) = self.sampler.asset.clone() else {
                    return;
                };
                let owner = self.active_sampler_id;
                let params = self.sampler.params.clone();
                self.sampler_ui.busy = true;
                let work = cx.background_spawn(async move {
                    let data = &asset.file.frames;
                    let n = data.len();
                    let a = ((n as f64 * start as f64 / 100.) as usize).min(n - 1);
                    let b = ((n as f64 * end as f64 / 100.) as usize).clamp(a + 1, n);
                    let rate = asset.file.sample_rate;
                    let cuts = sample_warp::detect_transients(&data[a..b], rate);
                    if cuts.len() > LIMIT + 1 {
                        sample_warp::slice_ranges(data, rate, a, b, LIMIT, true)
                            .into_iter()
                            .skip(1)
                            .map(|r| r.0)
                            .collect::<Vec<_>>()
                    } else {
                        cuts.into_iter()
                            .filter(|&i| i > 0 && i < b - a)
                            .map(|i| ((a + i) as f64 * 100. / n as f64) as f32)
                            .collect()
                    }
                });
                self.sampler_ui.task = Some(cx.spawn(async move |this, cx| {
                    let cuts = work.await;
                    let _ = this.update(cx, |this, cx| {
                        this.sampler_ui.task = None;
                        this.sampler_ui.busy = false;
                        if owner == this.active_sampler_id && this.sampler.params == params {
                            if cuts.is_empty() {
                                this.status_message =
                                    "No distinct hits found · try Regions or double-click to cut"
                                        .into();
                            } else {
                                this.sampler.params.chop.as_mut().unwrap().replace(cuts);
                                this.apply_chop(cx);
                            }
                        } else if this.sampler_ui.pending {
                            this.prepare_sampler(cx);
                        }
                        cx.notify();
                    });
                }));
                cx.notify();
                return;
            }
        }
        self.apply_chop(cx);
    }
}
