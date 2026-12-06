//! Editable snapshot and off-UI-thread preparation for opening projects.
use crate::audio::{AudioClip, AudioFile};
use elevate::{
    devices::utility_slot::UtilityState,
    musical::{
        clip::MidiClip,
        drums::DrumSession,
        time::{Meter, Tempo},
        track::{Track, TrackId},
    },
    project::{
        ProjectAudioClip, ProjectDoc, ProjectFrozenTrack, ProjectPiano, ProjectSampler,
        ProjectSynth, ProjectVstInstrument,
    },
};
use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    sync::Arc,
};

pub(super) struct PreparedFrozen {
    pub tracks: HashMap<TrackId, crate::ui::export::FrozenTrack>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Snapshot {
    pub tracks: Vec<Track>,
    pub midi: Vec<MidiClip>,
    pub audio: Vec<ProjectAudioClip>,
    pub pianos: Vec<ProjectPiano>,
    pub samplers: Vec<ProjectSampler>,
    pub synths: Vec<ProjectSynth>,
    pub vsts: Vec<ProjectVstInstrument>,
    pub drums: DrumSession,
    pub tempo: Tempo,
    pub meter: Meter,
    pub utility: UtilityState,
    pub master_chain: elevate::musical::fx::FxChain,
    pub navigation: elevate::project::ArrangementNavigation,
    pub automation: elevate::musical::track_automation::ArrangementAutomation,
    pub modulation: elevate::musical::modulation::ModulationMatrix,
    pub midi_bindings: Vec<elevate::musical::midi_map::MidiBinding>,
    pub levels: Vec<i32>,
    pub pans: Vec<i32>,
    pub track_colors: BTreeMap<TrackId, u32>,
    pub frozen_tracks: Vec<ProjectFrozenTrack>,
}

impl Snapshot {
    pub fn signature(&self) -> String {
        format!("{self:?}")
    }

    pub fn resolve_piano_sources(&mut self) -> Result<(), String> {
        for piano in &mut self.pianos {
            Self::resolve_piano_source(piano)?;
        }
        Ok(())
    }

    fn resolve_piano_source(piano: &mut ProjectPiano) -> Result<(), String> {
        let resolved =
            crate::audio::piano::resolve_soundfont_path(&piano.source).ok_or_else(|| {
                if piano.source.is_empty() {
                    "No SoundFont available to save the piano".to_owned()
                } else {
                    format!("Missing SoundFont: {}", piano.source)
                }
            })?;
        piano.source = std::fs::canonicalize(&resolved)
            .unwrap_or(resolved)
            .to_str()
            .ok_or("Non-UTF-8 path")?
            .into();
        let font = crate::audio::piano::load_soundfont(Path::new(&piano.source))?;
        let count = font
            .get_presets()
            .iter()
            .filter(|p| {
                u8::try_from(p.get_bank_number()).is_ok()
                    && u8::try_from(p.get_patch_number()).is_ok()
            })
            .count();
        if piano.preset as usize >= count {
            return Err("Nonexistent piano preset".into());
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn document(&self, name: &str) -> Result<ProjectDoc, String> {
        self.document_from(name, None)
    }

    pub fn document_from(&self, name: &str, previous: Option<&[u8]>) -> Result<ProjectDoc, String> {
        let doc = if let Some(bytes) = previous {
            ProjectDoc::import(bytes)?
        } else {
            ProjectDoc::new(name)?
        };
        doc.rename(name)?;
        self.write_document(&doc)?;
        Ok(doc)
    }

    pub fn write_document(&self, doc: &ProjectDoc) -> Result<(), String> {
        let tracks = elevate::musical::track::TrackSnapshot::capture(
            &self.tracks,
            &self.levels,
            &self.pans,
            0,
        )?;
        doc.reconcile_tracks(&self.tracks)?;
        doc.set_timing(self.tempo, self.meter)?;
        doc.set_master_utility(self.utility)?;
        doc.set_master_chain(&self.master_chain)?;
        doc.set_arrangement_navigation(&self.navigation)?;
        doc.set_track_automation(&self.automation)?;
        doc.set_modulation(&self.modulation)?;
        doc.set_midi_bindings(&self.midi_bindings)?;
        for entry in tracks.entries {
            doc.set_track_mix(entry.track.id, entry.mix)?;
        }
        doc.set_drum_session(&self.drums)?;
        doc.reconcile_session_clips(&self.midi, &self.audio)?;
        doc.set_pianos(&self.pianos)?;
        doc.set_samplers(&self.samplers)?;
        doc.set_synths(&self.synths)?;
        doc.set_vst_instruments(&self.vsts)?;
        doc.set_track_colors(&self.track_colors)?;
        doc.set_frozen_tracks(&self.frozen_tracks)?;
        Ok(())
    }

    pub fn relativize_sources(&mut self, root: &Path) -> Result<(), String> {
        for source in self
            .audio
            .iter_mut()
            .map(|clip| &mut clip.source)
            .chain(
                self.drums
                    .kit
                    .pieces
                    .iter_mut()
                    .flat_map(|piece| piece.layers.iter_mut().map(|layer| &mut layer.source)),
            )
            .chain(self.pianos.iter_mut().map(|piano| &mut piano.source))
            .chain(self.samplers.iter_mut().map(|sampler| &mut sampler.source))
            .chain(
                self.frozen_tracks
                    .iter_mut()
                    .map(|entry| &mut entry.wav_path),
            )
        {
            if let Ok(relative) = Path::new(source).strip_prefix(root) {
                *source = relative.to_str().ok_or("Non-UTF-8 path")?.into();
            }
        }
        Ok(())
    }

    pub fn load(path: &Path) -> Result<(Self, Vec<AudioClip>, Vec<u8>), String> {
        let doc = ProjectDoc::load(path)?;
        let mut snapshot = Self::from_document(&doc)?;
        let root = path.parent().ok_or("Project without parent folder")?;
        let audio = snapshot.prepare_resources(root, HashMap::new(), &[], &[])?;
        Ok((snapshot, audio, doc.snapshot()?))
    }

    pub fn from_document(doc: &ProjectDoc) -> Result<Self, String> {
        let (tracks, midi) = doc.materialize_midi_session()?;
        let (tempo, meter) = doc.timing()?;
        let mix = tracks
            .iter()
            .map(|t| doc.track_mix(t.id))
            .collect::<Result<Vec<_>, _>>()?;
        let mut snapshot = Self {
            tracks,
            midi,
            audio: doc.audio_clips()?,
            pianos: doc.pianos()?,
            samplers: doc.samplers()?,
            synths: doc.synths()?,
            vsts: doc.vst_instruments()?,
            drums: doc.drum_session()?.unwrap_or_default(),
            tempo,
            meter,
            utility: doc.master_utility()?,
            master_chain: doc.master_chain()?,
            navigation: doc.arrangement_navigation()?,
            automation: doc.track_automation()?,
            modulation: doc.modulation()?,
            midi_bindings: doc.midi_bindings()?.unwrap_or_else(|| {
                elevate::musical::midi_map::MidiMapper::new()
                    .bindings()
                    .to_vec()
            }),
            levels: mix.iter().map(|m| m.level).collect(),
            pans: mix.iter().map(|m| m.pan).collect(),
            track_colors: doc.track_colors()?,
            frozen_tracks: doc.frozen_tracks()?,
        };
        snapshot.validate_support()?;
        snapshot.midi.sort_by_key(|clip| clip.id.value());
        snapshot.audio.sort_by_key(|clip| clip.id.value());
        snapshot.pianos.sort_by_key(|piano| piano.id.0);
        Ok(snapshot)
    }

    pub fn prepare_resources(
        &mut self,
        root: &Path,
        files: HashMap<PathBuf, Arc<AudioFile>>,
        existing_pianos: &[ProjectPiano],
        previous: &[AudioClip],
    ) -> Result<Vec<AudioClip>, String> {
        let (audio, _) = self.prepare_resources_with_assets(
            root,
            files,
            existing_pianos,
            previous,
            &HashMap::new(),
            false,
        )?;
        Ok(audio)
    }

    pub fn prepare_resources_with_assets(
        &mut self,
        root: &Path,
        mut files: HashMap<PathBuf, Arc<AudioFile>>,
        existing_pianos: &[ProjectPiano],
        previous: &[AudioClip],
        shared_assets: &HashMap<String, PathBuf>,
        tolerant_soundfont: bool,
    ) -> Result<(Vec<AudioClip>, Vec<String>), String> {
        let mut warnings = Vec::new();
        for piano in &mut self.pianos {
            if !piano.source.is_empty() && !piano.source.starts_with("p2p-asset://") {
                piano.source = root
                    .join(&piano.source)
                    .to_str()
                    .ok_or("Non-UTF-8 path")?
                    .into();
            }
            if !existing_pianos.contains(piano) {
                match Self::resolve_piano_source(piano) {
                    Ok(()) => {
                        crate::instruments::Piano::restore_project(piano)?;
                    }
                    Err(err) if tolerant_soundfont => {
                        if let Some(default_bank) = crate::audio::piano::discover_soundfonts()
                            .into_iter()
                            .next()
                        {
                            let missing_name = Path::new(&piano.source)
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| piano.source.clone());
                            warnings.push(format!(
                                "SoundFont {missing_name} replaced with {}",
                                default_bank.name
                            ));
                            piano.source = default_bank.path.to_string_lossy().into_owned();
                            piano.preset = 0;
                            crate::instruments::Piano::restore_project(piano)?;
                        } else {
                            return Err(err);
                        }
                    }
                    Err(err) => return Err(err),
                }
            }
        }
        for sampler in &mut self.samplers {
            let resolved = resolve_audio_source(&sampler.source, root, shared_assets);
            sampler.source = resolved.to_str().ok_or("Non-UTF-8 sample path")?.into();
        }
        for piece in &mut self.drums.kit.pieces {
            for layer in &mut piece.layers {
                let resolved = resolve_audio_source(&layer.source, root, shared_assets);
                layer.source = resolved.to_str().ok_or("Non-UTF-8 path")?.into();
            }
        }
        for frozen in &mut self.frozen_tracks {
            let resolved = resolve_audio_source(&frozen.wav_path, root, shared_assets);
            let canonical = std::fs::canonicalize(&resolved).unwrap_or(resolved);
            if let Some(path_str) = canonical.to_str() {
                frozen.wav_path = path_str.into();
            }
        }
        let mut audio = Vec::new();
        for clip in &mut self.audio {
            let source = resolve_audio_source(&clip.source, root, shared_assets);
            let (source, file) = match files.get(&source) {
                Some(file) => (source, Arc::clone(file)),
                None => {
                    let source = std::fs::canonicalize(&source)
                        .map_err(|e| format!("Missing audio {}: {e}", source.display()))?;
                    let file = if let Some(file) = files.get(&source) {
                        Arc::clone(file)
                    } else {
                        let file = Arc::new(
                            AudioFile::decode(&source)
                                .map_err(|e| format!("{}: {e}", source.display()))?,
                        );
                        files.insert(source.clone(), file.clone());
                        file
                    };
                    (source, file)
                }
            };
            clip.source = source.to_str().ok_or("Non-UTF-8 path")?.into();
            let (file, processing) = if let Some(old) = previous.iter().find(|old| {
                old.id == clip.id
                    && Arc::ptr_eq(old.original_file(), &file)
                    && old.props.pitch_semitones == clip.props.pitch_semitones
                    && old.processing.edit.same_pcm(&clip.edit)
            }) {
                let mut processing = old.processing.clone();
                processing.edit.fades = clip.edit.fades;
                processing.edit.crossfade = clip.edit.crossfade;
                processing.edit.crossfade_root = clip.edit.crossfade_root;
                (old.file.clone(), processing)
            } else {
                crate::audio::sample_edit::Processing::prepare_for_bpm(
                    file,
                    clip.edit.clone(),
                    clip.props.pitch_semitones,
                    self.tempo.bpm(),
                )?
            };
            audio.push(AudioClip {
                processing,
                id: clip.id,
                name: clip.name.clone(),
                source_path_override: (file.source_path.as_deref() != Some(source.as_path()))
                    .then_some(source),
                file,
                track: self
                    .tracks
                    .iter()
                    .position(|t| t.id == clip.track)
                    .ok_or("Audio without track")?,
                start_beat: clip.start_beat,
                props: clip.props,
                trim_start: clip.trim_start,
                trim_len: clip.trim_len,
            });
        }
        Ok((audio, warnings))
    }

    pub fn prepare_frozen(&self) -> PreparedFrozen {
        let mut tracks = HashMap::new();
        let mut warnings = Vec::new();
        for entry in &self.frozen_tracks {
            let Some(track_index) = self.tracks.iter().position(|t| t.id == entry.track_id) else {
                continue;
            };
            let track_name = self.tracks[track_index].name.clone();
            let path = PathBuf::from(&entry.wav_path);
            match AudioFile::decode(&path) {
                Ok(file) => {
                    let clip = AudioClip {
                        processing: Default::default(),
                        id: elevate::musical::clip::ClipId::fresh(),
                        name: format!("{track_name} (Freeze)"),
                        file: Arc::new(file),
                        source_path_override: Some(path.clone()),
                        track: track_index,
                        start_beat: entry.start_beat,
                        props: Default::default(),
                        trim_start: 0.0,
                        trim_len: None,
                    };
                    tracks.insert(
                        entry.track_id,
                        crate::ui::export::FrozenTrack { clip, path },
                    );
                }
                Err(error) => warnings.push(format!(
                    "Frozen audio for \"{track_name}\" missing ({error}) · track unfrozen"
                )),
            }
        }
        PreparedFrozen { tracks, warnings }
    }

    pub fn validate_support(&self) -> Result<(), String> {
        let mut fx_ids = std::collections::HashSet::new();
        for track in &self.tracks {
            if !super::effects::unique_ids(track.chain.nodes(), &mut fx_ids) {
                return Err("Duplicate effect ID across tracks".into());
            }
            if let Some(id) = track.instrument {
                if !self.pianos.iter().any(|p| p.id == id)
                    && !self.samplers.iter().any(|s| s.id == id)
                    && !self.synths.iter().any(|s| s.id == id)
                    && !self.vsts.iter().any(|v| v.id == id)
                {
                    return Err(format!(
                        "{}: missing recoverable instrument state",
                        track.name
                    ));
                }
            }
            if crate::audio::effects::contains_vst(&track.chain)
                || (crate::audio::effects::needs_rack(&track.chain)
                    && super::effects::validate(track.chain.nodes()).is_ok())
            {
                super::effects::validate(track.chain.nodes())?;
                continue;
            }
            if !track.chain.bands().is_empty() {
                // Only accepts chains fully reconstructible from the document.
                crate::audio::effects::compile(
                    &track.chain,
                    &Default::default(),
                    &Default::default(),
                    &Default::default(),
                    48000,
                )?;
                continue;
            }
            if crate::audio::effects::needs_rack(&track.chain) {
                return Err(format!(
                    "{}: this FX chain requires state not yet recoverable; only Utility is supported",
                    track.name
                ));
            }
            elevate::devices::fx_gain::compile(&track.chain)?;
        }
        if !super::effects::unique_ids(self.master_chain.nodes(), &mut fx_ids) {
            return Err("Duplicate effect ID in Master FX".into());
        }
        if crate::audio::effects::contains_vst(&self.master_chain)
            || (crate::audio::effects::needs_rack(&self.master_chain)
                && super::effects::validate(self.master_chain.nodes()).is_ok())
        {
            super::effects::validate(self.master_chain.nodes())?;
        } else if !self.master_chain.bands().is_empty() {
            crate::audio::effects::compile(
                &self.master_chain,
                &Default::default(),
                &Default::default(),
                &Default::default(),
                48000,
            )?;
        } else if crate::audio::effects::needs_rack(&self.master_chain) {
            return Err(
                "Master: this FX chain requires state not yet recoverable; only Utility is supported"
                    .into(),
            );
        } else {
            elevate::devices::fx_gain::compile(&self.master_chain)?;
        }
        Ok(())
    }

    #[cfg(feature = "p2p")]
    pub fn conflicts_with(&self, local: &Self, remote: &Self) -> bool {
        (competing(&self.tracks, &local.tracks, &remote.tracks)
            && !(routing_values_only(&self.tracks, &local.tracks)
                && routing_values_only(&self.tracks, &remote.tracks)
                && !super::effects::competing_presets(&self.tracks, &local.tracks, &remote.tracks)))
            || competing(&self.drums, &local.drums, &remote.drums)
            || competing(&self.tempo, &local.tempo, &remote.tempo)
            || competing(&self.meter, &local.meter, &remote.meter)
            || competing(&self.automation, &local.automation, &remote.automation)
            || competing(&self.modulation, &local.modulation, &remote.modulation)
            || competing_by_id(&self.midi, &local.midi, &remote.midi, |clip| clip.id)
            || competing_audio(&self.audio, &local.audio, &remote.audio)
            || competing_by_id(&self.pianos, &local.pianos, &remote.pianos, |piano| {
                piano.id
            })
            || competing_by_id(
                &self.samplers,
                &local.samplers,
                &remote.samplers,
                |sampler| sampler.id,
            )
            || competing_by_id(&self.synths, &local.synths, &remote.synths, |synth| {
                synth.id
            })
            || conflicting_mix(self, local, remote)
    }
}

#[cfg(feature = "p2p")]
pub(super) fn same_track_settings(a: &Track, b: &Track) -> bool {
    *a == (Track {
        chain: a.chain.clone(),
        ..b.clone()
    })
}

// Each branch's crossover, level, and solo have independent Loro keys.
// They can be merged if both preserve the topology and all other parameters.
#[cfg(feature = "p2p")]
fn routing_values_only(base: &[Track], changed: &[Track]) -> bool {
    use elevate::musical::fx::{FxKind, FxNode};
    fn same_node(a: &FxNode, b: &FxNode) -> bool {
        if a.id != b.id || a.name != b.name || a.enabled != b.enabled {
            return false;
        }
        match (&a.kind, &b.kind) {
            (FxKind::Crossover { branches: x, .. }, FxKind::Crossover { branches: y, .. })
            | (FxKind::SerialChain { children: x }, FxKind::SerialChain { children: y })
            | (FxKind::ParallelChain { branches: x }, FxKind::ParallelChain { branches: y }) => {
                x.len() == y.len() && x.iter().zip(y).all(|(x, y)| same_node(x, y))
            }
            (x, y) => x == y,
        }
    }
    base.len() == changed.len()
        && base.iter().zip(changed).all(|(a, b)| {
            if a == b {
                return true;
            }
            let x = a.chain.nodes();
            let y = b.chain.nodes();
            x.len() == y.len()
                && x.iter().zip(y).all(|(x, y)| same_node(x, y))
                && same_track_settings(a, b)
        })
}

#[cfg(feature = "p2p")]
fn competing_audio(
    base: &[ProjectAudioClip],
    local: &[ProjectAudioClip],
    remote: &[ProjectAudioClip],
) -> bool {
    let index = |clips: &[ProjectAudioClip]| {
        clips
            .iter()
            .enumerate()
            .map(|(i, c)| (c.id, i))
            .collect::<HashMap<_, _>>()
    };
    let (l, r) = (index(local), index(remote));
    for b in base {
        let left = l.get(&b.id).map(|&i| &local[i]);
        let right = r.get(&b.id).map(|&i| &remote[i]);
        if !competing(&Some(b), &left, &right) {
            continue;
        }
        let (Some(x), Some(y)) = (left, right) else {
            return true;
        };
        // Position, processing, and each EQ control have independent keys in Loro.
        let placement =
            |c: &ProjectAudioClip| (c.track, c.start_beat, c.trim_start, c.trim_len, c.props);
        if competing(&placement(b), &placement(x), &placement(y))
            || competing(&b.name, &x.name, &y.name)
            || competing(&b.source, &x.source, &y.source)
            || (0..2).any(|i| competing(&b.edit.fades[i], &x.edit.fades[i], &y.edit.fades[i]))
            || competing(&b.edit.crossfade, &x.edit.crossfade, &y.edit.crossfade)
            || competing(&b.edit.ranges, &x.edit.ranges, &y.edit.ranges)
        {
            return true;
        }
    }
    let existing = index(base);
    local
        .iter()
        .any(|c| !existing.contains_key(&c.id) && r.get(&c.id).is_some_and(|&i| remote[i] != *c))
}

#[cfg(feature = "p2p")]
fn competing<T: PartialEq>(base: &T, local: &T, remote: &T) -> bool {
    local != base && remote != base && local != remote
}

#[cfg(feature = "p2p")]
fn competing_by_id<T: PartialEq, K: Eq + std::hash::Hash>(
    base: &[T],
    local: &[T],
    remote: &[T],
    id: impl Fn(&T) -> K,
) -> bool {
    let base: HashMap<_, _> = base.iter().map(|item| (id(item), item)).collect();
    let local: HashMap<_, _> = local.iter().map(|item| (id(item), item)).collect();
    let remote: HashMap<_, _> = remote.iter().map(|item| (id(item), item)).collect();
    base.keys()
        .chain(local.keys())
        .any(|key| competing(&base.get(key), &local.get(key), &remote.get(key)))
}

#[cfg(feature = "p2p")]
fn conflicting_mix(base: &Snapshot, local: &Snapshot, remote: &Snapshot) -> bool {
    fn controls(snapshot: &Snapshot) -> Vec<(elevate::musical::track::TrackId, i32)> {
        snapshot
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| (track.id, snapshot.levels[index]))
            .collect()
    }
    fn pans(snapshot: &Snapshot) -> Vec<(elevate::musical::track::TrackId, i32)> {
        snapshot
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| (track.id, snapshot.pans[index]))
            .collect()
    }
    competing_by_id(
        &controls(base),
        &controls(local),
        &controls(remote),
        |entry| entry.0,
    ) || competing_by_id(&pans(base), &pans(local), &pans(remote), |entry| entry.0)
}

// The worker decodes audio and prepares sfizz before publishing the session.
pub(super) type PreparedSampler = (
    elevate::musical::model::InstrumentId,
    elevate::devices::sampler::SamplerParams,
    Arc<crate::audio::sampler::SampleAsset>,
    crate::audio::sampler::SfizzEngine,
);

pub(super) type PreparedVst = (
    elevate::musical::model::InstrumentId,
    crate::audio::piano::PreparedPiano,
    String,
    PathBuf,
    Option<String>,
);

impl Snapshot {
    pub fn prepare_samplers(
        &self,
        previous: &[ProjectSampler],
    ) -> Result<Vec<PreparedSampler>, String> {
        use crate::instruments::sampler::{SampleAsset, Sampler};
        self.samplers
            .iter()
            .filter(|state| !previous.contains(state))
            .map(|state| {
                let asset = SampleAsset::load(Path::new(&state.source))
                    .map_err(|error| format!("Sample {}: {error}", state.source))?;
                let engine = Sampler::prepare(asset.clone(), state.params.clone())?;
                Ok((state.id, state.params.clone(), asset, engine))
            })
            .collect()
    }

    pub fn prepare_vsts(
        &self,
        config: &crate::audio::device::AudioConfig,
    ) -> Result<Vec<PreparedVst>, String> {
        if self.vsts.is_empty() {
            return Ok(Vec::new());
        }
        let mut catalog = None;
        let mut ready = Vec::with_capacity(self.vsts.len());
        for state in &self.vsts {
            let mut bundle = PathBuf::from(&state.bundle);
            let mut class_id = state.class_id.clone();
            if !bundle.exists() || class_id.is_empty() {
                let plugins = catalog.get_or_insert_with(crate::audio::vst3::scan::discover);
                if let Some(found) = plugins
                    .iter()
                    .filter(|p| {
                        p.instrument
                            && ((!class_id.is_empty()
                                && p.class_id.eq_ignore_ascii_case(&class_id))
                                || (class_id.is_empty() && p.name == state.name))
                    })
                    .min_by_key(|p| p.bridged)
                {
                    bundle = found.bundle.clone();
                    class_id = found.class_id.clone();
                }
            }
            if !bundle.exists() {
                return Err(format!(
                    "Missing VST3 instrument {} on this machine",
                    state.name
                ));
            }
            let (prepared, name) = if !class_id.is_empty() {
                crate::audio::piano::PreparedPiano::load_vst_preset(
                    bundle.clone(),
                    class_id.clone(),
                    state.preset.clone(),
                    config,
                )?
            } else {
                crate::audio::piano::PreparedPiano::load_vst(&bundle, config, None)?
            };
            ready.push((
                state.id,
                prepared,
                name,
                bundle,
                (!class_id.is_empty()).then_some(class_id),
            ));
        }
        Ok(ready)
    }

    /// Prepares VST3 instruments in tolerant mode (for P2P): loads those present on
    /// this machine and preserves missing ones in `missing` so they are not lost from the project.
    pub fn prepare_vsts_tolerant(
        &self,
        previous: &[ProjectVstInstrument],
        config: &crate::audio::device::AudioConfig,
    ) -> (Vec<PreparedVst>, Vec<ProjectVstInstrument>, Vec<String>) {
        if self.vsts.is_empty() {
            return (Vec::new(), Vec::new(), Vec::new());
        }
        let mut catalog = None;
        let mut ready = Vec::new();
        let mut missing = Vec::new();
        let mut warnings = Vec::new();
        for state in &self.vsts {
            let mut bundle = PathBuf::from(&state.bundle);
            let mut class_id = state.class_id.clone();
            if !bundle.exists() || class_id.is_empty() {
                let plugins = catalog.get_or_insert_with(crate::audio::vst3::scan::discover);
                if let Some(found) = plugins
                    .iter()
                    .filter(|p| {
                        p.instrument
                            && ((!class_id.is_empty()
                                && p.class_id.eq_ignore_ascii_case(&class_id))
                                || (class_id.is_empty() && p.name == state.name))
                    })
                    .min_by_key(|p| p.bridged)
                {
                    bundle = found.bundle.clone();
                    class_id = found.class_id.clone();
                }
            }
            if !bundle.exists() {
                warnings.push(format!(
                    "Missing VST3 instrument {} (muted locally)",
                    state.name
                ));
                missing.push(state.clone());
                continue;
            }
            if previous.contains(state) {
                continue;
            }
            let loaded = if !class_id.is_empty() {
                crate::audio::piano::PreparedPiano::load_vst_preset(
                    bundle.clone(),
                    class_id.clone(),
                    state.preset.clone(),
                    config,
                )
            } else {
                crate::audio::piano::PreparedPiano::load_vst(&bundle, config, None)
            };
            match loaded {
                Ok((prepared, name)) => ready.push((
                    state.id,
                    prepared,
                    name,
                    bundle,
                    (!class_id.is_empty()).then_some(class_id),
                )),
                Err(e) => {
                    warnings.push(format!("VST3 instrument {} bypassed ({e})", state.name));
                    missing.push(state.clone());
                }
            }
        }
        (ready, missing, warnings)
    }
}

fn resolve_audio_source(
    raw: &str,
    root: &Path,
    shared_assets: &HashMap<String, PathBuf>,
) -> PathBuf {
    if let Some(cached) = shared_assets.get(raw)
        && cached.is_file()
    {
        return cached.clone();
    }
    let candidate = if raw.starts_with("p2p-asset://") {
        PathBuf::from(raw)
    } else {
        root.join(raw)
    };
    if candidate.is_file() {
        return candidate;
    }
    if let Some(name) = raw.rsplit('/').next().filter(|n| !n.is_empty())
        && let Some(cached) = shared_assets.get(&format!("name:{name}"))
        && cached.is_file()
    {
        return cached.clone();
    }
    candidate
}
