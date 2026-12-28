//! Hay Chop operations. A separate instance uses the existing sampler player,
//! controller and snapshot, so live playing, projects and bounces share the map.
use crate::{
    audio::sampler::{SfizzEngine, transient_cuts},
    instruments::sampler::{SampleAsset, Sampler},
    ui::DawApp,
};
use elevate::{
    devices::filter::FilterMode,
    devices::sampler::{
        END, START, SamplerParams,
        chop::{LIMIT, Page, Playback},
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
    Playback(Playback),
    FirstPad(u8),
    Retrig,
    Keytrack,
    Filter,
    FilterMode(FilterMode),
    Regions(usize),
    Beats(f32),
    Hits(u8),
    Manual,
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
            let params = SamplerParams::chop_instrument();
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
        let p = &self.sampler.params;
        let Some(c) = p.slices().filter(|_| index <= p.active_cuts().count()) else {
            return;
        };
        let key = c.first_key + index as u8;
        self.select_drum_pad(index);
        self.press_sampler_key(key, 110);
    }
    pub(super) fn apply_chop(&mut self, cx: &mut Context<Self>) {
        self.sampler.params.sync_chop();
        self.track_revision = self.track_revision.wrapping_add(1);
        self.prepare_sampler(cx);
        cx.notify();
    }
    pub(super) fn chop_action(&mut self, action: Action, cx: &mut Context<Self>) {
        use Action::*;
        if self.sampler_ui.replacing == Some(self.active_sampler_id)
            && matches!(
                action,
                Clear | Manual | Regions(_) | Beats(_) | Hits(_) | Full
            )
        {
            self.status_message = "Loading a new sample · edit its slices when ready".into();
            cx.notify();
            return;
        }
        if matches!(action, Clear | Manual | Regions(_) | Beats(_) | Full) {
            self.sampler_ui
                .chop_analysis
                .remove(&self.active_sampler_id);
        }
        let p = &mut self.sampler.params;
        let (start, end) = (p.get(START), p.get(END));
        let Some(c) = p.chop.as_mut() else {
            return;
        };
        match action {
            Page(page) if page == c.page => return,
            Page(page) => c.select_page(page),
            Gate(g) if g == c.gate => return,
            Gate(g) => c.gate = g,
            Playback(playback) if c.playback == playback => return,
            Playback(playback) => c.playback = playback,
            FirstPad(key) => c.first_key = key.min(128 - LIMIT as u8),
            Retrig => c.retrig = !c.retrig,
            Keytrack => c.shot_keytrack = !c.shot_keytrack,
            Filter => p.filter = !p.filter,
            FilterMode(mode) => p.filter_mode = mode,
            Snap => c.snap = !c.snap,
            Loop => p.looped = !p.looped,
            Reverse => p.reverse = !p.reverse,
            Full => {
                p.set(START, 0.);
                p.set(END, 100.);
                if p.chop
                    .is_some_and(|c| c.page == elevate::devices::sampler::chop::Page::Classic)
                {
                    p.set(elevate::devices::sampler::CLASSIC_START, 0.);
                    p.set(elevate::devices::sampler::CLASSIC_LENGTH, 100.);
                }
                self.sampler_ui.wave_zoom = None;
            }
            Clear => c.replace([]),
            Manual => c.select_manual(),
            Regions(n) => c.replace_regions(start, end, n),
            Beats(beats) => {
                let Some(asset) = &self.sampler.asset else {
                    self.status_message = "Load a sample to slice by beat".into();
                    cx.notify();
                    return;
                };
                let step = (beats as f64 * 60. / self.timeline.tempo.bpm() / asset.file.duration()
                    * 100.) as f32;
                if !c.replace_beats(start, end, step) {
                    self.status_message =
                        format!("Over {LIMIT} slices · choose a longer division or trim the range");
                    cx.notify();
                    return;
                }
                c.division = beats;
            }
            Hits(sensitivity) => return self.analyze_chop(sensitivity, cx),
        }
        self.apply_chop(cx);
    }

    /// Keep playing the previous map while the worker computes the new one. A
    /// late analysis must never replace a new sample, range or hand-edited cut.
    fn analyze_chop(&mut self, sensitivity: u8, cx: &mut Context<Self>) {
        let id = self.active_sampler_id;
        let Some(asset) = self.sampler.asset.clone() else {
            self.status_message = "Load a sample to detect transients".into();
            cx.notify();
            return;
        };
        let mut params = self.sampler.params.clone();
        let Some(original) = params.slices().copied() else {
            return;
        };
        if self
            .sampler_ui
            .chop_analysis
            .get(&id)
            .is_some_and(|(s, _)| *s == sensitivity)
        {
            return;
        }
        let (start, end) = (params.get(START), params.get(END));
        params.chop.as_mut().unwrap().sensitivity = sensitivity;
        let worker = cx.background_executor().clone();
        let task = cx.spawn(async move |this, cx| {
            worker.timer(std::time::Duration::from_millis(85)).await;
            let audio = asset.clone();
            let cuts = worker
                .spawn(async move { transient_cuts(&audio, &params) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.sampler_ui.chop_analysis.remove(&id);
                cx.notify();
                let sampler = if id == this.active_sampler_id {
                    &mut this.sampler
                } else if let Some(inactive) = this.sampler_instances.get_mut(&id) {
                    inactive
                } else {
                    return;
                };
                let p = &mut sampler.params;
                if !sampler
                    .asset
                    .as_ref()
                    .is_some_and(|source| Arc::ptr_eq(source, &asset))
                    || (p.get(START), p.get(END)) != (start, end)
                {
                    return;
                }
                let Some(c) = p.chop.as_mut() else { return };
                if c.by != original.by
                    || !c.positions().eq(original.positions())
                    || c.positions()
                        .enumerate()
                        .any(|(i, _)| c.is_manual(i) != original.is_manual(i))
                {
                    return;
                }
                c.sensitivity = sensitivity;
                c.replace_transients(cuts);
                p.sync_chop();
                this.track_revision = this.track_revision.wrapping_add(1);
                this.prepare_sampler_id(id, cx);
            });
        });
        self.sampler_ui
            .chop_analysis
            .insert(id, (sensitivity, task));
        cx.notify();
    }
}
