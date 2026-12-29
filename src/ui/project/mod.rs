//! Local project management: save, prepare candidate, and publish without losing the current session.
pub(in crate::ui) mod autosave;
mod dialogs;
pub(in crate::ui) mod effects;
mod install;
pub(in crate::ui) mod instruments;
#[cfg(feature = "p2p")]
mod live;
mod location;
pub(super) use location::startup_project;
pub(in crate::ui) mod recent;
mod snapshot;
#[cfg(test)]
mod tests;
use super::DawApp;
use gpui::{AppContext, Context};
use snapshot::Snapshot;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

#[derive(Default)]
pub(super) struct ProjectUi {
    pub path: Option<PathBuf>,
    pub dirty: bool,
    saved: Option<String>,
    document: Option<Vec<u8>>,
    checked: Option<Instant>,
    pub(super) task: Option<gpui::Task<()>>,
    dialog: Option<gpui::Task<()>>,
    pub autosave_last: Option<Instant>,
    autosave_hash: Option<u64>,
    autosave_generation: u64,
    pub autosave_label: Option<String>,
    pub autosave_task: Option<gpui::Task<()>>,
    recovery_available: Option<(PathBuf, String)>,
    recovered_unsaved: bool,
    pub recent: Vec<PathBuf>,
    #[cfg(feature = "p2p")]
    shared: Option<live::SharedProject>,
    #[cfg(feature = "p2p")]
    alias: Option<String>,
    #[cfg(feature = "p2p")]
    identity_dialog: Option<live::IdentityDialog>,
    #[cfg(feature = "p2p")]
    share_invite: Option<live::ShareInvite>,
}

impl ProjectUi {
    fn set_saved_signature(&mut self, signature: String) {
        self.saved = Some(signature);
        self.recovered_unsaved = false;
    }

    fn check_signature(&mut self, signature: Result<String, String>) {
        if self.saved.is_none() {
            self.saved = signature.as_ref().ok().cloned();
        }
        self.dirty = self.recovered_unsaved
            || signature.is_err()
            || signature.ok().as_ref() != self.saved.as_ref();
    }

    pub fn new() -> Self {
        Self {
            recovery_available: autosave::detect_recovery(),
            recent: recent::load(),
            ..Default::default()
        }
    }
}

impl DawApp {
    pub(super) fn project_instruments(
        &self,
        tracks: &[elevate::musical::track::Track],
    ) -> Result<Vec<elevate::project::ProjectVstInstrument>, String> {
        let mut vsts = Vec::new();
        for id in tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_vst_id(*id))
        {
            if vsts
                .iter()
                .any(|v: &elevate::project::ProjectVstInstrument| v.id == id)
            {
                continue;
            }
            let inst = if id == self.vst.id {
                Some(&self.vst)
            } else {
                self.vst_instances.get(&id)
            };
            if let Some(inst) = inst
                && inst.ready()
                && let Some(editor) = inst.editor()
            {
                let preset = editor.project_preset()?;
                let bundle = inst
                    .bundle
                    .as_ref()
                    .and_then(|p| p.to_str())
                    .unwrap_or_default()
                    .to_owned();
                vsts.push(elevate::project::ProjectVstInstrument {
                    id,
                    name: inst.name.clone(),
                    class_id: inst.class.clone().unwrap_or_default(),
                    bundle,
                    preset,
                });
            }
        }
        #[cfg(feature = "p2p")]
        if let Some(shared) = &self.project.shared {
            for preserved in shared.preserved_vsts() {
                let in_use = tracks.iter().any(|t| t.instrument == Some(preserved.id));
                if in_use && !vsts.iter().any(|v| v.id == preserved.id) {
                    vsts.push(preserved.clone());
                }
            }
        }
        vsts.sort_by_key(|v| v.id.0);
        Ok(vsts)
    }

    fn session_snapshot(&self) -> Result<Snapshot, String> {
        let mut tracks = self.tracks.clone();
        let mut master_chain = self.master_chain.clone();
        for (id, effect) in &self.vst_effects.instances {
            if master_chain.find(*id).is_some() {
                master_chain.set_vst_preset(*id, effect.editor.project_preset()?);
            }
        }
        for track in &mut tracks {
            track.midi_enabled = false;
            for (id, effect) in &self.vst_effects.instances {
                if track.chain.find(*id).is_some() {
                    track
                        .chain
                        .set_vst_preset(*id, effect.editor.project_preset()?);
                }
            }
        }
        let mut midi: Vec<_> = self
            .timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .cloned()
            .collect();
        midi.sort_by_key(|c| c.id.value());
        let mut audio = self
            .timeline
            .audio_clips()
            .map(|c| c.project_metadata(self.tracks.get(c.track).ok_or("Audio without track")?.id))
            .collect::<Result<Vec<_>, String>>()?;
        audio.sort_by_key(|c| c.id.value());
        let mut pianos = Vec::new();
        for id in tracks.iter().filter_map(|t| t.instrument) {
            if pianos
                .iter()
                .any(|p: &elevate::project::ProjectPiano| p.id == id)
            {
                continue;
            }
            if id == self.instrument.id() {
                pianos.push(self.instrument.project_state());
            } else if let Some(piano) = self.piano_instances.get(&id) {
                pianos.push(piano.project_state());
            }
        }
        pianos.sort_by_key(|piano| piano.id.0);
        let mut samplers = Vec::new();
        for id in tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_sampler_id(*id))
        {
            if let Ok(snapshot) = self.sampler_snapshot(id) {
                samplers.push(elevate::project::ProjectSampler {
                    id,
                    source: snapshot
                        .asset
                        .source
                        .to_str()
                        .ok_or("Non-UTF-8 sample path")?
                        .into(),
                    params: snapshot.params,
                });
            }
        }
        samplers.sort_by_key(|sampler| sampler.id.0);
        samplers.dedup_by_key(|sampler| sampler.id);
        let mut synths = Vec::new();
        for id in tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_synth_id(*id))
        {
            synths.push(elevate::project::ProjectSynth {
                id,
                params: self.synth_snapshot(id),
            });
        }
        synths.sort_by_key(|synth| synth.id.0);
        synths.dedup_by_key(|synth| synth.id);
        let vsts = self.project_instruments(&tracks)?;
        let mut automation = self.timeline.automation.clone();
        let valid_ids: Vec<_> = tracks.iter().map(|t| t.id).collect();
        automation.retain_tracks(&valid_ids);
        let mut modulation = self.timeline.modulation.clone();
        modulation.routes.retain(|r| valid_ids.contains(&r.track));
        let mut frozen_tracks: Vec<_> = self
            .frozen_tracks
            .iter()
            .filter_map(|(&track_id, frozen)| {
                frozen
                    .path
                    .to_str()
                    .map(|p| elevate::project::ProjectFrozenTrack {
                        track_id,
                        wav_path: p.into(),
                        start_beat: frozen.clip.start_beat,
                    })
            })
            .collect();
        frozen_tracks.sort_by_key(|entry| entry.track_id.0);
        let mut track_colors = std::collections::BTreeMap::new();
        for (i, track) in tracks.iter().enumerate() {
            if let Some(Some(color)) = self.ds.track_color_override.get(i).copied() {
                track_colors.insert(track.id, color);
            }
        }
        Ok(Snapshot {
            tracks,
            midi,
            audio,
            pianos,
            samplers,
            synths,
            vsts,
            drums: self.pattern_editor.session.clone(),
            tempo: self.timeline.tempo,
            meter: self.timeline.meter,
            utility: self.utility.state(),
            master_chain,
            navigation: self.timeline.navigation.clone(),
            automation,
            modulation,
            midi_bindings: self.midi_mapper.bindings().to_vec(),
            levels: self.track_levels.clone(),
            pans: self.track_pans.clone(),
            track_colors,
            frozen_tracks,
        })
    }

    fn session_signature(&self) -> Result<String, String> {
        Ok(self.session_snapshot()?.signature())
    }

    pub(super) fn refresh_project_dirty(&mut self) {
        if self
            .project
            .checked
            .is_some_and(|t| t.elapsed() < Duration::from_millis(500))
        {
            return;
        }
        self.project.checked = Some(Instant::now());
        let signature = self.session_signature();
        self.project.check_signature(signature);
        if !self.project.dirty {
            self.project.dirty = self
                .session_snapshot()
                .is_ok_and(|s| s.validate_support().is_err());
        }
    }

    #[cfg(all(
        any(target_os = "linux", target_os = "windows"),
        target_arch = "x86_64"
    ))]
    pub(super) fn update_restart_blocker(&mut self) -> Option<&'static str> {
        #[cfg(feature = "p2p")]
        if self.project.shared.is_some() {
            return Some("updates.shared");
        }
        if self.project_busy()
            || self.transport_active()
            || self.is_gesture_active()
            || self.project.dialog.is_some()
            || self.project.autosave_task.is_some()
            || self.project.recovery_available.is_some()
        {
            return Some("updates.busy");
        }
        // A final edit can be newer than the cached title-bar dirty flag.
        self.project.checked = None;
        self.refresh_project_dirty();
        self.project.dirty.then_some("updates.unsaved")
    }

    pub(super) fn project_busy(&self) -> bool {
        self.project.task.is_some()
            || self.timeline.sample_editor.job.is_some()
            || self.import_task.is_some()
            || self.collect_task.is_some()
            || self.script_task.is_some()
            || self.vst_task.is_some()
            || self.sampler_ui.busy
            || !self.sampler_ui.chop_analysis.is_empty()
            || self.vst_effects.task.is_some()
            || self.is_any_recording()
    }

    fn request_live_vst_presets(&self) -> Result<RefreshRequests, String> {
        let mut insts = Vec::new();
        for id in self
            .tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_vst_id(*id))
        {
            if insts.iter().any(|(seen, _)| *seen == id) {
                continue;
            }
            let inst = if id == self.vst.id {
                Some(&self.vst)
            } else {
                self.vst_instances.get(&id)
            };
            if let Some(inst) = inst
                && inst.ready()
                && let Some(editor) = inst.editor()
            {
                insts.push((id, editor.request_refresh_preset()?));
            }
        }
        let mut effects = Vec::new();
        for (&id, effect) in &self.vst_effects.instances {
            let active = self.master_chain.find(id).is_some()
                || self.tracks.iter().any(|t| t.chain.find(id).is_some());
            if active {
                effects.push((id, effect.editor.request_refresh_preset()?));
            }
        }
        Ok((insts, effects))
    }

    fn save_project_to(&mut self, path: PathBuf, from_picker: bool, cx: &mut Context<Self>) {
        if self.project_busy() {
            self.status_message = "Wait for the current operation to finish".into();
            return;
        }
        let snapshot = match (|| {
            let snapshot = self.session_snapshot()?;
            snapshot.validate_support()?;
            Ok::<_, String>(snapshot)
        })() {
            Ok(s) => s,
            Err(e) => {
                self.status_message = e;
                cx.notify();
                return;
            }
        };
        #[cfg(feature = "p2p")]
        let shared = match self.shared_document_for_save(&snapshot) {
            Ok(shared) => shared,
            Err(error) => {
                self.status_message = error;
                cx.notify();
                return;
            }
        };
        #[cfg(not(feature = "p2p"))]
        let shared = None;
        let previous = shared
            .or_else(|| self.history_doc_bytes())
            .or_else(|| self.project.document.clone());
        let refresh = self.request_live_vst_presets();
        self.status_message = "Saving project…".into();
        let job = cx.background_spawn(async move {
            let mut snapshot = snapshot;
            apply_refreshed_vst_presets(&mut snapshot, refresh?)?;
            let signature = snapshot.signature();
            let file = if from_picker {
                location::project_file_path(&path)?
            } else {
                path
            };
            snapshot.resolve_piano_sources()?;
            let name = file.file_stem().unwrap_or_default().to_string_lossy();
            let root = file.parent().ok_or("Project without parent folder")?;
            snapshot.relativize_sources(root)?;
            let doc = snapshot.document_from(&name, previous.as_deref())?;
            doc.commit_change("Project saved", crate::ui::history::unix_now_secs());
            let bytes = doc.snapshot()?;
            doc.save(&file)
                .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok::<_, String>((file, bytes, signature))
        });
        self.project.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.project.task = None;
                match result {
                    Ok((path, document, signature)) => {
                        this.status_message = format!("Project saved to {}", path.display());
                        this.project.recent = recent::record(&path);
                        this.project.path = Some(path);
                        this.sync_loro_history_bytes(&document, "Project saved");
                        this.project.document = Some(document);
                        this.project.set_saved_signature(signature);
                        this.project.checked = None;
                        this.refresh_project_dirty();
                        if !this.project.dirty {
                            this.project
                                .clear_session_autosave(&autosave::autosave_path());
                        }
                    }
                    Err(e) => this.status_message = format!("Could not save: {e}"),
                }
                cx.notify();
            });
        }));
    }

    pub(in crate::ui) fn open_project_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.project_busy() {
            self.status_message = "Wait for the current operation to finish".into();
            return;
        }
        let before = self.session_signature();
        let target = path.clone();
        self.status_message = "Preparing project…".into();
        let config = self.settings.audio.saved.clone();
        let registry = self.lua_components.registry.clone();
        let rate = config.sample_rate.unwrap_or(48_000);
        let job = cx.background_spawn(async move {
            let (snapshot, audio, document) = Snapshot::load(&target)?;
            let effects =
                effects::prepare(&snapshot.tracks, &[], &snapshot.master_chain, None, &config)?;
            let components = effects::prepare_components(
                &snapshot.tracks,
                &snapshot.master_chain,
                &registry,
                rate,
            )?;
            let samplers = snapshot.prepare_samplers(&[])?;
            let vsts = snapshot.prepare_vsts(&config)?;
            let frozen = snapshot.prepare_frozen();
            Ok::<_, String>((
                snapshot, audio, document, effects, components, samplers, vsts, frozen,
            ))
        });
        self.project.task = Some(cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                this.project.task = None;
                if this.session_signature() != before || this.project_busy() {
                    this.status_message = "Open cancelled: session changed while loading".into();
                } else {
                    this.status_message = match result {
                        Ok((
                            snapshot,
                            audio,
                            document,
                            effects,
                            components,
                            samplers,
                            vsts,
                            frozen,
                        )) => {
                            let warnings = frozen.warnings.clone();
                            match this.install_project(
                                snapshot, audio, path, document, effects, components, samplers,
                                vsts, frozen,
                            ) {
                                Ok(()) if warnings.is_empty() => {
                                    "Project opened · Arrangement restored".into()
                                }
                                Ok(()) => warnings.join(" · "),
                                Err(e) => e,
                            }
                        }
                        Err(e) => {
                            format!("Could not open project: {e}. Current session preserved")
                        }
                    };
                }
                cx.notify();
            });
        }));
    }
}

type PresetReply = std::sync::mpsc::Receiver<Result<elevate::musical::fx::VstPreset, String>>;
type RefreshRequests = (
    Vec<(elevate::musical::model::InstrumentId, PresetReply)>,
    Vec<(elevate::musical::fx::FxId, PresetReply)>,
);
fn apply_refreshed_vst_presets(
    snapshot: &mut Snapshot,
    (insts, effects): RefreshRequests,
) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(5);
    for (id, rx) in insts {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(Ok(preset)) => {
                if let Some(vst) = snapshot.vsts.iter_mut().find(|v| v.id == id) {
                    vst.preset = preset;
                }
            }
            Ok(Err(error)) => return Err(error),
            Err(error) => {
                return Err(format!("VST3 instrument state capture failed ({error})"));
            }
        }
    }
    for (id, rx) in effects {
        let remaining = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(remaining) {
            Ok(Ok(preset)) => {
                if snapshot.master_chain.find(id).is_some() {
                    snapshot.master_chain.set_vst_preset(id, preset.clone());
                }
                for track in &mut snapshot.tracks {
                    if track.chain.find(id).is_some() {
                        track.chain.set_vst_preset(id, preset.clone());
                    }
                }
            }
            Ok(Err(error)) => return Err(error),
            Err(error) => {
                return Err(format!("VST3 effect state capture failed ({error})"));
            }
        }
    }
    Ok(())
}
