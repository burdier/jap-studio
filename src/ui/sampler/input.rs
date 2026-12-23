use crate::{
    instruments::sampler::{SAMPLER_ID, SampleAsset, Sampler},
    ui::DawApp,
};
use elevate::{
    devices::sampler::{self, PlayMode},
    musical::track::{TrackEdit, TrackKind},
};
use gpui::{AppContext, Context, PathPromptOptions};
use std::path::PathBuf;

impl DawApp {
    /// Each insertion creates an editable instance on its own track.
    pub(in crate::ui) fn insert_sampler_track(&mut self) {
        // Preserves clip remapping, selection, groups, and mix from the shared controller.
        self.edit_track_structure(TrackEdit::Insert);
        if let Some(track) = self.tracks.get_mut(self.cursor_row) {
            track.name = "Hay Sampler".into();
            track.kind = TrackKind::Synth;
            self.add_sampler(self.cursor_row);
        }
    }

    pub(in crate::ui) fn sampler_selected(&self) -> bool {
        self.tracks
            .get(self.cursor_row)
            .and_then(|t| t.instrument)
            .is_some_and(|id| self.is_sampler_id(id))
    }
    pub(in crate::ui) fn add_sampler(&mut self, track: usize) {
        self.add_sampler_kind(track, false);
    }
    pub(super) fn add_sampler_kind(&mut self, track: usize, chop: bool) {
        if track >= self.tracks.len() {
            return;
        }
        if self.tracks[track].kind == TrackKind::Group {
            self.status_message = "Add the sampler to a child track of the Thread".into();
            return;
        }
        let existing = self
            .tracks
            .get(track)
            .and_then(|t| t.instrument)
            .filter(|id| self.is_sampler_id(*id) && self.is_chop_id(*id) == chop);
        let id = existing.unwrap_or_else(|| {
            if self.tracks.iter().any(|t| t.instrument == Some(SAMPLER_ID)) {
                elevate::musical::model::InstrumentId::fresh()
            } else {
                SAMPLER_ID
            }
        });
        if id != self.active_sampler_id && !self.sampler_instances.contains_key(&id) {
            self.sampler_instances.insert(id, Sampler::default());
        }
        self.tracks[track].instrument = Some(id);
        self.detach_non_drum_clip_targets();
        self.activate_sampler(id);
        if existing.is_none() && (chop || self.sampler.params.chop.is_some()) {
            let mut next = Sampler::default();
            next.configure_audio(self.settings.audio.saved.clone());
            if chop {
                next.params = sampler::SamplerParams::new_chop();
            }
            self.sampler = next;
        }
        self.sampler_ui.wave_zoom = None;
        self.sampler_ui.wave_hover = None;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.mix_vst();
        self.cursor_row = track;
        self.open_track_instrument(self.tracks[track].id);
        self.sync_midi_focus();
        self.publish_routing_edit();
        self.status_message = if chop {
            "Hay Chop · drop a sample or choose Load sample"
        } else {
            "Hay Sampler · load or drag a sample · M toggles MIDI keyboard"
        }
        .into();
    }
    pub(in crate::ui) fn choose_sample(&mut self, cx: &mut Context<Self>) {
        if self.sampler_ui.picker.is_some() {
            return;
        }
        let prompt = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Load sample".into()),
        });
        self.sampler_ui.picker = Some(cx.spawn(async move |this, cx| {
            let result = prompt.await;
            let _ = this.update(cx, |this, cx| {
                this.sampler_ui.picker = None;
                match result {
                    Ok(Ok(Some(paths))) => {
                        if let Some(path) = paths.first() {
                            this.load_sample(path.clone(), cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => this.status_message = "Could not open the sample picker".into(),
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn load_sample(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.load_sample_with_root(path, None, cx);
    }

    pub(in crate::ui) fn load_sample_with_root(
        &mut self,
        path: PathBuf,
        root: Option<(u8, i32)>,
        cx: &mut Context<Self>,
    ) {
        if elevate::explorer::EntryKind::for_file(&path) == elevate::explorer::EntryKind::Hydrogen {
            self.import_hydrogen(path, None, cx);
            cx.notify();
            return;
        }
        let Some(target) = self
            .tracks
            .get(self.cursor_row)
            .filter(|t| t.instrument == Some(self.active_sampler_id))
            .map(|t| t.id)
        else {
            return;
        };
        let target_instrument = self.active_sampler_id;
        self.load_sample_into(target, target_instrument, path, root, cx);
    }

    /// Loads a sample into a specific Hay Sampler track/instance,
    /// even if the cursor is on another track (e.g., when dragging from the Arrangement).
    pub(in crate::ui) fn load_sample_into(
        &mut self,
        target: elevate::musical::track::TrackId,
        target_instrument: elevate::musical::model::InstrumentId,
        path: PathBuf,
        root: Option<(u8, i32)>,
        cx: &mut Context<Self>,
    ) {
        if self.sampler_ui.busy {
            self.status_message = "Wait for the sample to finish preparing".into();
            return;
        }
        self.sampler_ui.busy = true;
        let mut params = if target_instrument == self.active_sampler_id {
            self.sampler.params.clone()
        } else {
            self.sampler_instances
                .get(&target_instrument)
                .map(|s| s.params.clone())
                .unwrap_or_default()
        };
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
        self.status_message = format!("Loading {}…", path.display());
        let work = cx.background_spawn(async move {
            let asset = SampleAsset::load(&path)?;
            let engine = Sampler::prepare(asset.clone(), params.clone())?;
            Ok::<_, String>((asset, engine, params))
        });
        self.sampler_ui.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.sampler_ui.busy = false;
                this.sampler_ui.task = None;
                if !this
                    .tracks
                    .iter()
                    .any(|t| t.id == target && t.instrument == Some(target_instrument))
                {
                    this.status_message =
                        "Load discarded: the sampler was removed from the track".into();
                } else {
                    match result {
                        Ok((asset, engine, params)) => {
                            this.commit_history_now("");
                            if target_instrument == this.active_sampler_id {
                                if root.is_some() || params.chop.is_some() {
                                    this.sampler.params = params;
                                }
                                this.sampler_ui.wave_zoom = None;
                                this.sampler_ui.wave_hover = None;
                                this.sampler_ui.drums.clear();
                                this.sampler.install(asset, engine);
                                this.status_message = format!(
                                    "{} · ready in {}",
                                    this.sampler.name(),
                                    if this.sampler.params.chop.is_some() {
                                        "Hay Chop"
                                    } else {
                                        "Hay Sampler"
                                    }
                                );
                            } else if let Some(sampler) =
                                this.sampler_instances.get_mut(&target_instrument)
                            {
                                if root.is_some() || params.chop.is_some() {
                                    sampler.params = params;
                                }
                                sampler.install(asset, engine);
                                this.status_message = "Sampler loaded on its track".into();
                            }
                            this.track_revision = this.track_revision.wrapping_add(1);
                            this.publish_routing_edit();
                            this.commit_history_now("Load sample");
                        }
                        Err(error) => this.status_message = error,
                    }
                }
                if this.sampler_ui.pending {
                    this.prepare_sampler(cx);
                }
                cx.notify();
            });
        }));
    }

    /// Returns the `(TrackId, InstrumentId)` of the currently visible Hay Sampler (or the first existing one).
    pub(in crate::ui) fn active_sampler_target(
        &self,
    ) -> Option<(
        elevate::musical::track::TrackId,
        elevate::musical::model::InstrumentId,
    )> {
        if let Some(track_id) = self.fx.editor_track
            && let Some(track) = self.tracks.iter().find(|t| t.id == track_id)
            && let Some(inst) = track.instrument
            && self.is_sampler_id(inst)
        {
            return Some((track.id, inst));
        }
        if let Some(track) = self
            .tracks
            .iter()
            .find(|t| t.instrument == Some(self.active_sampler_id))
        {
            return Some((track.id, self.active_sampler_id));
        }
        self.tracks.iter().find_map(|t| {
            t.instrument
                .filter(|id| self.is_sampler_id(*id))
                .map(|id| (t.id, id))
        })
    }

    /// Sends the active Arrangement clip (Audio or MIDI) to Hay Sampler.
    /// If trimmed/processed Audio, writes an exact WAV of the trim; if MIDI, bounces it.
    pub(in crate::ui) fn drop_arrangement_clip_into_sampler(
        &mut self,
        kind: crate::ui::timeline::DragKind,
        cx: &mut Context<Self>,
    ) {
        let previous_selected = self.selected_tracks.clone();
        let previous_cursor_id = self.tracks.get(self.cursor_row).map(|t| t.id);
        let (target_track, target_sampler) = match self.active_sampler_target() {
            Some(pair) => pair,
            None => {
                self.insert_sampler_track();
                if !previous_selected.is_empty() {
                    let valid: Vec<_> = previous_selected
                        .iter()
                        .copied()
                        .filter(|id| self.tracks.iter().any(|t| t.id == *id))
                        .collect();
                    if !valid.is_empty() {
                        self.selected_tracks = valid;
                    }
                }
                if let Some(prev_id) = previous_cursor_id
                    && let Some(prev_index) = self.tracks.iter().position(|t| t.id == prev_id)
                {
                    self.cursor_row = prev_index;
                    self.sync_midi_focus();
                }
                let Some(pair) = self.active_sampler_target() else {
                    return;
                };
                pair
            }
        };
        self.activate_sampler(target_sampler);
        self.open_track_instrument_panel(target_track);

        match kind {
            crate::ui::timeline::DragKind::Midi => {
                self.bounce_midi_to_sampler(target_track, target_sampler);
            }
            crate::ui::timeline::DragKind::Audio => {
                let Some(clip) = self.timeline.active_audio().cloned() else {
                    self.status_message = "Select an audio clip to send to the Sampler".into();
                    return;
                };
                let untrimmed = clip.trim_start <= 0.0005
                    && clip.trim_len.is_none()
                    && clip.processing.edit == Default::default()
                    && clip.props.pitch_semitones == 0;
                if untrimmed
                    && let Some(path) = clip
                        .source_path_override
                        .as_ref()
                        .or(clip.file.source_path.as_ref())
                {
                    self.load_sample_into(target_track, target_sampler, path.clone(), None, cx);
                    return;
                }
                let rate = clip.file.sample_rate;
                let total = clip.file.frames.len();
                let start = ((clip.trim_start * f64::from(rate)).round() as usize).min(total);
                let end = (((clip.trim_start + clip.length_seconds()) * f64::from(rate)).round()
                    as usize)
                    .clamp(start, total);
                if end <= start {
                    self.status_message = "The audio clip is empty".into();
                    return;
                }
                let gain = clip.props.gain_linear();
                let frames: Vec<[f32; 2]> = clip.file.frames[start..end]
                    .iter()
                    .map(|&[l, r]| [l * gain, r * gain])
                    .collect();
                let safe_name: String = clip
                    .name
                    .chars()
                    .map(|ch| {
                        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                            ch
                        } else {
                            '_'
                        }
                    })
                    .take(32)
                    .collect();
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis())
                    .unwrap_or(0);
                let mut dir = self.settings.export.saved.directory.clone();
                if let Ok(rest) = dir.strip_prefix("~")
                    && let Some(home) = dirs::home_dir()
                {
                    dir = home.join(rest);
                }
                dir.push("bounces");
                let out_path = dir.join(format!("{safe_name}_sample_{stamp}.wav"));
                self.status_message = format!("Preparing «{}» for Hay Sampler…", clip.name);
                let job = cx.background_spawn(async move {
                    if let Some(parent) = out_path.parent() {
                        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    write_wav_i16(&out_path, rate, &frames)?;
                    Ok::<PathBuf, String>(out_path)
                });
                cx.spawn(async move |this, cx| {
                    let result = job.await;
                    let _ = this.update(cx, |this, cx| {
                        match result {
                            Ok(path) => {
                                this.load_sample_into(target_track, target_sampler, path, None, cx)
                            }
                            Err(e) => this.status_message = format!("Sampler: {e}"),
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }
    pub(in crate::ui) fn prepare_sampler(&mut self, cx: &mut Context<Self>) {
        if self.sampler_ui.busy {
            self.sampler_ui.pending = true;
            return;
        }
        self.sampler_ui.pending = false;
        let Some(asset) = self.sampler.asset.clone() else {
            return;
        };
        let target_instrument = self.active_sampler_id;
        self.sampler_ui.busy = true;
        let params = self.sampler.params.clone();
        let work = cx.background_spawn(async move {
            Sampler::prepare(asset.clone(), params).map(|engine| (asset, engine))
        });
        self.sampler_ui.task = Some(cx.spawn(async move |this, cx| {
            let result = work.await;
            let _ = this.update(cx, |this, cx| {
                this.sampler_ui.busy = false;
                this.sampler_ui.task = None;
                let pending = this.sampler_ui.pending;
                if !this
                    .tracks
                    .iter()
                    .any(|t| t.instrument == Some(target_instrument))
                {
                    this.status_message = "Preparation discarded: the sampler was removed".into();
                } else if !pending || target_instrument != this.active_sampler_id {
                    match result {
                        Ok((asset, engine)) => {
                            if target_instrument == this.active_sampler_id {
                                this.sampler.install(asset, engine);
                            } else if let Some(sampler) =
                                this.sampler_instances.get_mut(&target_instrument)
                            {
                                sampler.install(asset, engine);
                            }
                            this.track_revision = this.track_revision.wrapping_add(1);
                            let live = this.player.is_some() || this.file_playback.is_some();
                            if live {
                                this.publish_routing_edit();
                                this.status_message = "Sampler updated · playback continues".into();
                            } else {
                                this.status_message = "Sampler updated · play to listen".into();
                            }
                        }
                        Err(e) => this.status_message = e,
                    }
                }
                if pending {
                    this.sampler_ui.pending = false;
                    this.prepare_sampler(cx);
                }
                cx.notify();
            });
        }));
    }
    pub(in crate::ui) fn set_sample_param(
        &mut self,
        id: usize,
        value: f32,
        cx: &mut Context<Self>,
    ) {
        self.sampler.params.set(id, value);
        self.track_revision = self.track_revision.wrapping_add(1);
        if let Some((cc, v)) = sampler::live_control(&self.sampler.params, id) {
            self.sampler.update_live_param(id);
            if let Some(player) = &self.player
                && player.has_instrument(self.active_sampler_id)
            {
                player.send_sampler_control(self.active_sampler_id, cc, v);
            }
        } else if self.sampler_ui.drag.is_none() && self.sampler_ui.wave_drag.is_none() {
            self.prepare_sampler(cx);
        }
        if id == sampler::TUNE
            && self.sampler.params.chop.is_some()
            && self.sampler.params.mode == PlayMode::OneShot
            && self.sampler_ui.drag.is_none()
        {
            self.prepare_sampler(cx);
        }
        let spec = sampler::PARAMS[id];
        self.status_message = format!(
            "{} · {:.2} {}",
            spec.name,
            self.sampler.params.get(id),
            spec.unit
        );
        cx.notify();
    }
    pub(in crate::ui) fn sample_mode(&mut self, mode: PlayMode, cx: &mut Context<Self>) {
        self.sampler.params.mode = mode;
        self.track_revision = self.track_revision.wrapping_add(1);
        self.prepare_sampler(cx);
        cx.notify();
    }
    pub(in crate::ui) fn finish_sample_drag(&mut self, cx: &mut Context<Self>) {
        if self.sampler_ui.wave_drag.take().is_some() {
            self.prepare_sampler(cx);
        }
        if let Some((id, _, _)) = self.sampler_ui.drag.take() {
            if sampler::live_control(&self.sampler.params, id).is_none()
                || (id == sampler::TUNE
                    && self.sampler.params.chop.is_some()
                    && self.sampler.params.mode == PlayMode::OneShot)
            {
                self.prepare_sampler(cx);
            }
        }
    }
}

fn write_wav_i16(
    path: &std::path::Path,
    sample_rate: u32,
    frames: &[[f32; 2]],
) -> Result<(), String> {
    use std::io::Write;
    let data_bytes = (frames.len() * 4) as u32;
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    file.write_all(b"RIFF").map_err(|e| e.to_string())?;
    file.write_all(&(36 + data_bytes).to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(b"WAVEfmt ").map_err(|e| e.to_string())?;
    file.write_all(&16u32.to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(&1u16.to_le_bytes())
        .map_err(|e| e.to_string())?; // PCM
    file.write_all(&2u16.to_le_bytes())
        .map_err(|e| e.to_string())?; // Stereo
    file.write_all(&sample_rate.to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(&(sample_rate * 4).to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(&4u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(&16u16.to_le_bytes())
        .map_err(|e| e.to_string())?;
    file.write_all(b"data").map_err(|e| e.to_string())?;
    file.write_all(&data_bytes.to_le_bytes())
        .map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(frames.len() * 4);
    for &[l, r] in frames {
        buf.extend_from_slice(&((l.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
        buf.extend_from_slice(&((r.clamp(-1.0, 1.0) * 32767.0).round() as i16).to_le_bytes());
    }
    file.write_all(&buf).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())
}
