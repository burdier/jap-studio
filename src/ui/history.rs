//! Persistent global history backed by Loro (`ProjectDoc` + `CommitOptions` + `Frontiers`).
//! Each settled edit (in any view or window) is recorded as a real CRDT commit
//! stored inside the `.loro` file, enabling Ctrl+Z / Ctrl+Y and instant time-travel.
mod plugins;
mod samplers;
use super::DawApp;
use crate::audio::{AudioClip, AudioFile};
use elevate::{
    devices::utility_slot::UtilityState,
    musical::{
        clip::{ClipId, MidiClip},
        drums::DrumSession,
        fx::{FxChain, FxNode},
        midi_map::{MidiBinding, MidiMapper},
        modulation::ModulationMatrix,
        time::{Meter, Tempo},
        track::{Track, TrackSnapshot},
    },
    project::{
        ArrangementNavigation, ProjectCommit, ProjectDoc, ProjectPiano, ProjectSampler,
        ProjectSynth,
    },
};
use gpui::{Context, MouseButton, Task, div, prelude::*, px, rgb, rgba};
use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const MAX_COMMITS_SHOWN: usize = 256;
const CHECK_INTERVAL: Duration = Duration::from_millis(60);
const SETTLE_DELAY: Duration = Duration::from_millis(220);
const MIN_SPLIT_AGE: Duration = Duration::from_millis(120);

/// Lightweight summary of current state used only to detect changes and generate
/// human-readable Loro commit descriptions without duplicating history in RAM.
#[derive(Clone)]
struct HistorySummary {
    tracks: Vec<Track>,
    track_levels: Vec<i32>,
    track_pans: Vec<i32>,
    master_utility: UtilityState,
    audio_count: usize,
    midi_count: usize,
    midi_clips: Vec<MidiClip>,
    drums: DrumSession,
    tempo: Tempo,
    meter: Meter,
    navigation: ArrangementNavigation,
    automation: elevate::musical::track_automation::ArrangementAutomation,
    modulation: ModulationMatrix,
    midi_bindings: Vec<MidiBinding>,
    master_chain: elevate::musical::fx::FxChain,
    pianos: Vec<ProjectPiano>,
    samplers: Vec<ProjectSampler>,
    synths: Vec<ProjectSynth>,
    vsts: Result<Vec<elevate::project::ProjectVstInstrument>, String>,
}

#[derive(Default)]
pub(in crate::ui) struct ProjectHistory {
    /// Live Loro CRDT document accumulating project deltas and commits.
    pub doc: Option<ProjectDoc>,
    /// Chronological list of commits read from Loro's `OpLog`.
    pub commits: Vec<ProjectCommit>,
    /// Index of the active commit in `commits`.
    pub cursor: usize,
    pub open: bool,
    /// State signature corresponding to the commit at `cursor`.
    current_signature: u64,
    last_summary: Option<HistorySummary>,
    last_check: Option<Instant>,
    pending: Option<(u64, HistorySummary, Instant)>,
    /// Real timer to settle commits even when GPUI is idle with no new events.
    settle_task: Option<Task<()>>,
    requested: Option<(usize, Option<String>)>,
    /// O(1) cache of decoded audio files (`Arc<AudioFile>`) for zero-I/O time-travel.
    audio_files: HashMap<PathBuf, Arc<AudioFile>>,
    /// Latest known version of each audio clip (to reuse `Processing` when PCM is unchanged).
    audio_clips: HashMap<ClipId, AudioClip>,
    // UI-only state. A Loro frontier survives history truncation and branching.
    clip_focus: HashMap<Vec<u8>, super::timeline::ClipSelection>,
}

impl ProjectHistory {
    pub fn can_undo(&self) -> bool {
        self.cursor > 0 && !self.commits.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        self.cursor + 1 < self.commits.len()
    }

    pub fn len(&self) -> usize {
        self.commits.len()
    }
}

pub(in crate::ui) fn unix_now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(in crate::ui) fn unix_to_calendar(unix_secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    #[cfg(unix)]
    {
        let t = unix_secs as libc::time_t;
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        unsafe {
            libc::localtime_r(&t, &mut tm);
        }
        (
            tm.tm_year + 1900,
            (tm.tm_mon + 1).max(1) as u32,
            tm.tm_mday.max(1) as u32,
            tm.tm_hour.clamp(0, 23) as u32,
            tm.tm_min.clamp(0, 59) as u32,
            tm.tm_sec.clamp(0, 59) as u32,
        )
    }
    #[cfg(not(unix))]
    {
        // Pure civil calendar conversion (Howard Hinnant, UTC) without CRT-dependent FFI.
        let secs = unix_secs.max(0);
        let days = secs / 86_400;
        let rem = (secs % 86_400) as u32;
        let hour = rem / 3600;
        let min = (rem % 3600) / 60;
        let sec = rem % 60;
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = (z - era * 146_097) as u64;
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = (yoe as i64) + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
        let year = (y + i64::from(m <= 2)) as i32;
        (year, m, d, hour, min, sec)
    }
}

pub(in crate::ui) fn format_commit_time(unix_secs: i64) -> String {
    if unix_secs <= 0 {
        return "—".into();
    }
    let (ny, nm, nd, _, _, _) = unix_to_calendar(unix_now_secs());
    let (y, m, d, h, min, sec) = unix_to_calendar(unix_secs);
    if y == ny && m == nm && d == nd {
        format!("{h:02}:{min:02}:{sec:02}")
    } else {
        format!("{d:02}/{m:02} {h:02}:{min:02}")
    }
}

pub(in crate::ui) fn local_hhmm() -> String {
    let (_, _, _, h, min, _) = unix_to_calendar(unix_now_secs());
    format!("{h:02}:{min:02}")
}

/// Copies all persisted state from a historical `ProjectDoc` into `dest`
/// (used when branching from a past commit without losing any subsystem).
fn copy_project_doc_state(from: &ProjectDoc, dest: &ProjectDoc) -> Result<(), String> {
    let (tracks, midi) = from.materialize_midi_session()?;
    let (tempo, meter) = from.timing()?;
    let nav = from.arrangement_navigation()?;
    let auto = from.track_automation()?;
    let modulation = from.modulation()?;
    let audio = from.audio_clips()?;
    let pianos = from.pianos()?;
    let samplers = from.samplers()?;
    let synths = from.synths()?;
    let master_chain = from.master_chain()?;
    let master_utility = from.master_utility()?;

    dest.reconcile_tracks(&tracks)?;
    dest.set_timing(tempo, meter)?;
    dest.set_arrangement_navigation(&nav)?;
    dest.set_track_automation(&auto)?;
    dest.set_modulation(&modulation)?;
    if let Some(bindings) = from.midi_bindings()? {
        dest.set_midi_bindings(&bindings)?;
    } else {
        dest.set_midi_bindings(&[])?;
    }
    dest.set_master_utility(master_utility)?;
    dest.set_master_chain(&master_chain)?;
    for track in &tracks {
        if let Ok(mix) = from.track_mix(track.id) {
            dest.set_track_mix(track.id, mix)?;
        }
    }
    if let Ok(Some(drums)) = from.drum_session() {
        dest.set_drum_session(&drums)?;
    }
    dest.reconcile_session_clips(&midi, &audio)?;
    dest.set_pianos(&pianos)?;
    dest.set_samplers(&samplers)?;
    dest.set_synths(&synths)?;
    dest.set_vst_instruments(&from.vst_instruments()?)?;
    Ok(())
}

// Two saved routings can have identical nodes and revision counters.
// Include the cables in both the undo key and the autosave change check.
fn hash_master_fx(chain: &FxChain, h: &mut impl Hasher) {
    format!("{:?} {:?}", chain.nodes(), chain.wiring()).hash(h);
}

impl DawApp {
    pub(in crate::ui) fn is_gesture_active(&self) -> bool {
        self.track_control_drag.is_some()
            || self.mixer_drag.is_some()
            || self.track_reorder_drag.is_some()
            || self.split_drag.is_some()
            || self.timeline.tempo_drag.is_some()
            || self.timeline.holds_clip_layout()
            || self.timeline.dragging_fade()
            || self.timeline.overlap.dragging()
            || self.timeline.automation_dragging()
            || self.timeline.sample_editor.anchor.is_some()
            || self.piano_roll.drag.is_some()
            || self.piano_roll.pitch_drag.is_some()
            || self.piano_roll.paint_stroke.is_some()
            || self.piano_roll.lane_span.is_some()
            || self.piano_roll.accent_drag.is_some()
            || self.piano_roll.control_drag
            || self.pattern_editor.is_dragging()
            || self.piano_ui.drag.is_some()
            || self.piano_ui.mic_drag.is_some()
            || self.piano_ui.wheel_drag.is_some()
            || self.sampler_ui.drag.is_some()
            || self.sampler_ui.wave_drag.is_some()
            || self.synth_ui.dragging()
    }

    fn collect_project_pianos(&self, tracks: &[Track]) -> Vec<ProjectPiano> {
        let mut pianos = Vec::new();
        for id in tracks.iter().filter_map(|t| t.instrument) {
            if pianos.iter().any(|p: &ProjectPiano| p.id == id) {
                continue;
            }
            if id == self.instrument.id() {
                pianos.push(self.instrument.project_state());
            } else if let Some(piano) = self.piano_instances.get(&id) {
                pianos.push(piano.project_state());
            }
        }
        pianos.sort_by_key(|p| p.id.0);
        pianos
    }

    fn collect_project_samplers(&self, tracks: &[Track]) -> Vec<ProjectSampler> {
        let mut samplers = Vec::new();
        for id in tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_sampler_id(*id))
        {
            if samplers.iter().any(|s: &ProjectSampler| s.id == id) {
                continue;
            }
            let sampler = if id == self.active_sampler_id {
                Some(&self.sampler)
            } else {
                self.sampler_instances.get(&id)
            };
            if let Some(sampler) = sampler {
                let source = sampler
                    .asset
                    .as_ref()
                    .and_then(|a| a.source.to_str())
                    .unwrap_or("")
                    .to_owned();
                samplers.push(ProjectSampler {
                    id,
                    source,
                    params: sampler.params.clone(),
                });
            }
        }
        samplers.sort_by_key(|s| s.id.0);
        samplers
    }

    fn collect_project_synths(&self, tracks: &[Track]) -> Vec<ProjectSynth> {
        let mut synths = Vec::new();
        for id in tracks
            .iter()
            .filter_map(|t| t.instrument)
            .filter(|id| self.is_synth_id(*id))
        {
            if synths.iter().any(|s: &ProjectSynth| s.id == id) {
                continue;
            }
            synths.push(ProjectSynth {
                id,
                params: self.synth_snapshot(id),
            });
        }
        synths.sort_by_key(|s| s.id.0);
        synths
    }

    fn capture_summary(&self) -> (HistorySummary, u64) {
        let mut midi_clips: Vec<MidiClip> = self
            .timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .cloned()
            .collect();
        midi_clips.sort_by_key(|c| c.id.value());
        let audio_count = self.timeline.audio_clip_count();
        let midi_count = midi_clips.len();
        let master_utility = self.utility.state();
        let midi_bindings = self.midi_mapper.bindings().to_vec();
        let pianos = self.collect_project_pianos(&self.tracks);
        let samplers = self.collect_project_samplers(&self.tracks);
        let synths = self.collect_project_synths(&self.tracks);

        let mut h = DefaultHasher::new();
        let vsts = self.project_instruments(&self.tracks);
        let mut tracks = self.tracks.clone();
        let mut master_chain = self.master_chain.clone();
        for (id, effect) in &self.vst_effects.instances {
            if let Ok(preset) = effect.editor.project_preset() {
                master_chain.set_vst_preset(*id, preset.clone());
                for track in &mut tracks {
                    track.chain.set_vst_preset(*id, preset.clone());
                }
            }
        }
        format!("{vsts:?}").hash(&mut h);
        format!("{tracks:?}").hash(&mut h);
        self.track_levels.hash(&mut h);
        self.track_pans.hash(&mut h);
        format!("{master_utility:?}").hash(&mut h);
        let mut audio_refs: Vec<&AudioClip> = self.timeline.audio_clips().collect();
        audio_refs.sort_by_key(|c| c.id.value());
        for c in audio_refs {
            c.id.value().hash(&mut h);
            c.name.hash(&mut h);
            c.track.hash(&mut h);
            c.start_beat.to_bits().hash(&mut h);
            c.trim_start.to_bits().hash(&mut h);
            c.trim_len.map(f64::to_bits).hash(&mut h);
            format!("{:?}", c.props).hash(&mut h);
            format!("{:?}", c.processing.edit).hash(&mut h);
        }
        for c in &midi_clips {
            format!("{c:?}").hash(&mut h);
        }
        format!("{:?}", self.pattern_editor.session).hash(&mut h);
        format!("{:?}", self.timeline.tempo).hash(&mut h);
        format!("{:?}", self.timeline.meter).hash(&mut h);
        format!("{:?}", self.timeline.navigation).hash(&mut h);
        format!("{:?}", self.timeline.automation).hash(&mut h);
        format!("{:?}", self.timeline.modulation).hash(&mut h);
        format!("{midi_bindings:?}").hash(&mut h);
        hash_master_fx(&master_chain, &mut h);
        format!("{pianos:?}").hash(&mut h);
        format!("{samplers:?}").hash(&mut h);
        format!("{synths:?}").hash(&mut h);

        let summary = HistorySummary {
            tracks,
            vsts,
            track_levels: self.track_levels.clone(),
            track_pans: self.track_pans.clone(),
            master_utility,
            audio_count,
            midi_count,
            midi_clips,
            drums: self.pattern_editor.session.clone(),
            tempo: self.timeline.tempo,
            meter: self.timeline.meter,
            navigation: self.timeline.navigation.clone(),
            automation: self.timeline.automation.clone(),
            modulation: self.timeline.modulation.clone(),
            midi_bindings,
            master_chain,
            pianos,
            samplers,
            synths,
        };
        (summary, h.finish())
    }

    pub(in crate::ui) fn current_project_hash(&self) -> u64 {
        let (_, hash) = self.capture_summary();
        hash
    }

    /// Exports the live history `.loro` bytes so `Ctrl+S` and autosave
    /// preserve all commits and messages in the saved file.
    pub(in crate::ui) fn history_doc_bytes(&self) -> Option<Vec<u8>> {
        self.history.doc.as_ref()?.snapshot().ok()
    }

    fn cache_current_audio(&mut self) {
        let clips: Vec<AudioClip> = self.timeline.audio_clips().cloned().collect();
        for clip in clips {
            let orig = clip.original_file().clone();
            if let Some(path) = orig.source_path.clone() {
                self.history.audio_files.insert(path, orig.clone());
            }
            if let Some(path) = clip.source_path_override.clone() {
                self.history.audio_files.insert(path, orig);
            }
            self.history.audio_clips.insert(clip.id, clip);
        }
    }

    /// Synchronizes the complete live DAW state into `doc`.
    fn write_live_state_to_doc(
        &self,
        doc: &ProjectDoc,
        summary: &HistorySummary,
    ) -> Result<(), String> {
        let vsts = summary.vsts.as_ref().map_err(Clone::clone)?;
        let mut tracks = summary.tracks.clone();
        for track in &mut tracks {
            track.midi_enabled = false;
        }
        let mut midi: Vec<_> = self
            .timeline
            .midi_clip
            .iter()
            .chain(&self.timeline.other_midi_clips)
            .cloned()
            .collect();
        midi.sort_by_key(|c| c.id.value());

        let mut audio = Vec::new();
        for clip in self.timeline.audio_clips() {
            if let Some(track) = self.tracks.get(clip.track)
                && let Ok(meta) = clip.project_metadata(track.id)
            {
                audio.push(meta);
            }
        }
        audio.sort_by_key(|c| c.id.value());

        let pianos = self.collect_project_pianos(&tracks);
        // A coalesced edit can commit the preceding summary after a new WAV
        // has arrived. Use the sampler state at this exact history point.
        let samplers: Vec<_> = summary
            .samplers
            .iter()
            .filter(|s| !s.source.is_empty())
            .cloned()
            .collect();
        let synths = self.collect_project_synths(&tracks);

        let track_snapshot =
            TrackSnapshot::capture(&tracks, &self.track_levels, &self.track_pans, 0)?;
        doc.reconcile_tracks(&tracks)?;
        doc.set_timing(self.timeline.tempo, self.timeline.meter)?;
        doc.set_arrangement_navigation(&self.timeline.navigation)?;
        doc.set_track_automation(&self.timeline.automation)?;
        doc.set_modulation(&self.timeline.modulation)?;
        doc.set_midi_bindings(self.midi_mapper.bindings())?;
        doc.set_master_utility(self.utility.state())?;
        doc.set_master_chain(&summary.master_chain)?;
        doc.set_vst_instruments(vsts)?;
        for entry in track_snapshot.entries {
            doc.set_track_mix(entry.track.id, entry.mix)?;
        }
        doc.set_drum_session(&self.pattern_editor.session)?;
        doc.reconcile_session_clips(&midi, &audio)?;
        doc.set_pianos(&pianos)?;
        doc.set_samplers(&samplers)?;
        doc.set_synths(&synths)?;
        Ok(())
    }

    /// Starts a clean Loro document with an initial commit.
    pub(in crate::ui) fn reset_history(&mut self, label: &str) {
        self.history.settle_task = None;
        self.history.audio_files.clear();
        self.history.audio_clips.clear();
        self.history.clip_focus.clear();
        self.cache_current_audio();
        let (summary, signature) = self.capture_summary();
        let name = self
            .project
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "session".into());
        if let Ok(doc) = ProjectDoc::new(&name) {
            let _ = self.write_live_state_to_doc(&doc, &summary);
            doc.commit_change(label, unix_now_secs());
            let commits = doc.history_commits(MAX_COMMITS_SHOWN);
            self.history.cursor = commits.len().saturating_sub(1);
            self.history.commits = commits;
            self.history.doc = Some(doc);
        } else {
            self.history.doc = None;
            self.history.commits.clear();
            self.history.cursor = 0;
        }
        self.history.current_signature = signature;
        self.history.last_summary = Some(summary);
        self.history.pending = None;
        self.history.last_check = Some(Instant::now());
    }

    /// Loads persisted CRDT history from an opened or recovered `.loro` file,
    /// preserving all prior commits with their original messages and timestamps.
    pub(in crate::ui) fn load_loro_history(&mut self, bytes: &[u8], fallback_label: &str) {
        self.history.audio_files.clear();
        self.history.audio_clips.clear();
        self.history.clip_focus.clear();
        self.sync_loro_history_bytes(bytes, fallback_label);
    }

    /// Updates the live Loro document after `Ctrl+S` while preserving the in-RAM audio cache.
    pub(in crate::ui) fn sync_loro_history_bytes(&mut self, bytes: &[u8], fallback_label: &str) {
        self.history.settle_task = None;
        self.cache_current_audio();
        let (summary, signature) = self.capture_summary();
        match ProjectDoc::import(bytes) {
            Ok(doc) => {
                let mut commits = doc.history_commits(MAX_COMMITS_SHOWN);
                if commits.is_empty() {
                    let _ = self.write_live_state_to_doc(&doc, &summary);
                    doc.commit_change(fallback_label, unix_now_secs());
                    commits = doc.history_commits(MAX_COMMITS_SHOWN);
                }
                self.history.cursor = commits.len().saturating_sub(1);
                self.history.commits = commits;
                self.history.doc = Some(doc);
                self.history.current_signature = signature;
                self.history.last_summary = Some(summary);
                self.history.pending = None;
                self.history.last_check = Some(Instant::now());
            }
            Err(_) => self.reset_history(fallback_label),
        }
    }

    fn record_loro_commit(&mut self, summary: HistorySummary, signature: u64, label: String) {
        self.cache_current_audio();
        let Some(doc) = self.history.doc.as_ref() else {
            self.reset_history(&label);
            return;
        };

        // If the user undid and makes a new edit, fork the Loro document at `anchor.frontiers`
        // to prune the discarded future branch and ensure Ctrl+Z always steps back 1-by-1
        // without ever returning to already-undone steps.
        if self.history.cursor + 1 < self.history.commits.len()
            && let Some(anchor) = self.history.commits.get(self.history.cursor).cloned()
        {
            match doc.checkout_commit(&anchor.frontiers) {
                Ok(branched) => {
                    self.history.doc = Some(branched);
                }
                Err(_) => {
                    if let Ok(past) = doc.checkout_commit(&anchor.frontiers)
                        && copy_project_doc_state(&past, doc).is_ok()
                    {
                        doc.commit_change(
                            &format!("Revert to: {}", anchor.message),
                            unix_now_secs(),
                        );
                    }
                }
            }
        }

        let Some(doc) = self.history.doc.as_ref() else {
            return;
        };
        if self.write_live_state_to_doc(doc, &summary).is_ok() {
            doc.commit_change(&label, unix_now_secs());
            let commits = doc.history_commits(MAX_COMMITS_SHOWN);
            if !commits.is_empty() {
                self.history.cursor = commits.len() - 1;
                self.history.commits = commits;
            }
            self.history.current_signature = signature;
            self.history.last_summary = Some(summary);
        }
        self.history.pending = None;
        self.history.settle_task = None;
    }

    pub(in crate::ui) fn remember_clip_selection(&mut self) {
        let Some(anchor) = self.history.commits.get(self.history.cursor) else {
            return;
        };
        self.history.clip_focus.insert(
            anchor.frontiers.clone(),
            self.timeline.clip_selection(self.cursor_row),
        );
        if self.history.clip_focus.len() > MAX_COMMITS_SHOWN {
            let commits = &self.history.commits;
            self.history
                .clip_focus
                .retain(|key, _| commits.iter().any(|c| &c.frontiers == key));
        }
    }

    /// Synchronously records a discrete history step (e.g. adding or deleting a note)
    /// so Ctrl+Z always undoes exactly one operation at a time, no matter how fast edits occur.
    pub(in crate::ui) fn commit_history_now(&mut self, label: impl Into<String>) {
        self.history.settle_task = None;
        self.history.pending = None;
        let _ = self.timeline.take_history_dirty();
        if self.history.doc.is_none() || self.history.commits.is_empty() {
            self.reset_history("Session start");
        }
        let (summary, hash) = self.capture_summary();
        if hash == self.history.current_signature {
            return;
        }
        let requested = label.into();
        let label = if requested.is_empty() {
            self.history
                .last_summary
                .as_ref()
                .map(|prev| describe_change(prev, &summary))
                .unwrap_or_else(|| "Edit".into())
        } else {
            requested
        };
        self.record_loro_commit(summary, hash, label);
    }

    fn schedule_history_settle(&mut self, expected_hash: u64, cx: &mut Context<Self>) {
        self.history.settle_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE_DELAY).await;
            let _ = this.update(cx, |this, cx| {
                if this.is_gesture_active() || this.project_busy_for_history() {
                    // Retry once the gesture ends.
                    this.history.settle_task = None;
                    return;
                }
                let matches_pending = this
                    .history
                    .pending
                    .as_ref()
                    .is_some_and(|(h, _, _)| *h == expected_hash);
                if matches_pending {
                    this.flush_pending_history();
                    cx.notify();
                }
            });
        }));
    }

    fn flush_pending_history(&mut self) {
        let (summary, hash) = self.capture_summary();
        if hash == self.history.current_signature {
            self.history.pending = None;
            self.history.settle_task = None;
            return;
        }
        let label = self
            .history
            .last_summary
            .as_ref()
            .map(|prev| describe_change(prev, &summary))
            .unwrap_or_else(|| "Edit".into());
        self.record_loro_commit(summary, hash, label);
    }

    pub(in crate::ui) fn tick_history(&mut self, cx: &mut Context<Self>) {
        if let Some((index, message)) = self.history.requested.take() {
            if self.project_busy() {
                self.status_message = "Wait for the current operation to finish".into();
            } else if let Err(error) = self.restore_history(index, message, cx) {
                self.status_message = format!("History: {error}");
            }
            return;
        }
        if self.history.doc.is_none() || self.history.commits.is_empty() {
            self.reset_history("Session start");
            return;
        }
        if self.is_gesture_active() || self.project_busy_for_history() {
            return;
        }
        let force_check = self.timeline.take_history_dirty();
        if !force_check
            && self
                .history
                .last_check
                .is_some_and(|t| t.elapsed() < CHECK_INTERVAL)
        {
            return;
        }
        self.history.last_check = Some(Instant::now());
        let (summary, hash) = self.capture_summary();
        if hash == self.history.current_signature {
            self.history.pending = None;
            self.history.settle_task = None;
            return;
        }
        let now = Instant::now();
        match self.history.pending.take() {
            Some((pending_hash, pending_summary, since)) if pending_hash == hash => {
                if since.elapsed() >= SETTLE_DELAY {
                    let label = self
                        .history
                        .last_summary
                        .as_ref()
                        .map(|prev| describe_change(prev, &summary))
                        .unwrap_or_else(|| "Edit".into());
                    self.record_loro_commit(summary, hash, label);
                } else {
                    self.history.pending = Some((pending_hash, pending_summary, since));
                    if self.history.settle_task.is_none() {
                        self.schedule_history_settle(hash, cx);
                    }
                }
            }
            Some((prev_hash, prev_summary, since))
                if since.elapsed() >= MIN_SPLIT_AGE
                    && prev_hash != self.history.current_signature =>
            {
                // There was a previous discrete edit not yet settled before this new action:
                // committing it first prevents two distinct edits from collapsing into one Ctrl+Z.
                let prev_label = self
                    .history
                    .last_summary
                    .as_ref()
                    .map(|prev| describe_change(prev, &prev_summary))
                    .unwrap_or_else(|| "Edit".into());
                self.record_loro_commit(prev_summary, prev_hash, prev_label);
                self.history.pending = Some((hash, summary, now));
                self.schedule_history_settle(hash, cx);
            }
            _ => {
                self.history.pending = Some((hash, summary, now));
                self.schedule_history_settle(hash, cx);
            }
        }
    }

    pub(in crate::ui) fn undo_project(&mut self) {
        self.history.settle_task = None;
        // If there is a recent unsettled change, commit it to Loro first so Redo is not lost.
        let (summary, hash) = self.capture_summary();
        if hash != self.history.current_signature {
            let label = self
                .history
                .last_summary
                .as_ref()
                .map(|prev| describe_change(prev, &summary))
                .unwrap_or_else(|| "Edit".into());
            self.record_loro_commit(summary, hash, label);
        }
        if !self.history.can_undo() {
            self.status_message = "Nothing to undo".into();
            return;
        }
        let target = self.history.cursor - 1;
        let label = self.history.commits[self.history.cursor].message.clone();
        self.jump_history(target, Some(format!("↶ Undid: {label}")));
    }

    pub(in crate::ui) fn redo_project(&mut self) {
        self.history.settle_task = None;
        if !self.history.can_redo() {
            self.status_message = "Nothing to redo".into();
            return;
        }
        let target = self.history.cursor + 1;
        let label = self.history.commits[target].message.clone();
        self.jump_history(target, Some(format!("↷ Redid: {label}")));
    }

    /// Real Loro time-travel: reconstructs exact state from `doc.checkout_commit(frontiers)`.
    pub(in crate::ui) fn jump_history(&mut self, index: usize, message: Option<String>) {
        self.history.settle_task = None;
        self.history.requested = Some((index, message));
    }

    fn apply_history(
        &mut self,
        index: usize,
        message: Option<String>,
        historical: ProjectDoc,
        restored: plugins::Restored,
    ) {
        self.cache_current_audio();
        let Some(commit) = self.history.commits.get(index).cloned() else {
            return;
        };
        let (tracks, midi_clips) = match historical.materialize_midi_session() {
            Ok(pair) => pair,
            Err(error) => {
                self.status_message = format!("Loro history: {error}");
                return;
            }
        };
        let (tempo, meter) = match historical.timing() {
            Ok(t) => t,
            Err(error) => {
                self.status_message = format!("Loro history: {error}");
                return;
            }
        };
        let navigation = historical.arrangement_navigation().unwrap_or_default();
        let automation = historical.track_automation().unwrap_or_default();
        let modulation = historical.modulation().unwrap_or_default();
        let midi_bindings = historical
            .midi_bindings()
            .ok()
            .flatten()
            .unwrap_or_default();
        let master_utility = historical.master_utility().ok();
        let master_chain = historical.master_chain().unwrap_or_default();
        let drums = historical.drum_session().ok().flatten().unwrap_or_default();
        let mut levels = Vec::with_capacity(tracks.len());
        let mut pans = Vec::with_capacity(tracks.len());
        for track in &tracks {
            let (level, pan) = historical
                .track_mix(track.id)
                .map_or((75, 50), |m| (m.level, m.pan));
            levels.push(level);
            pans.push(pan);
        }

        // Resolve audio clips using the O(1) in-memory cache and the restored BPM.
        let project_root = self
            .project
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf);
        let project_audio = historical.audio_clips().unwrap_or_default();
        let mut restored_audio = Vec::with_capacity(project_audio.len());
        for clip in project_audio {
            let Some(track_idx) = tracks.iter().position(|t| t.id == clip.track) else {
                continue;
            };
            let raw_path = PathBuf::from(&clip.source);
            let resolved_path = if raw_path.is_absolute() {
                raw_path
            } else if let Some(root) = &project_root {
                root.join(&raw_path)
            } else {
                raw_path
            };
            let file_opt = self
                .history
                .audio_files
                .get(&resolved_path)
                .cloned()
                .or_else(|| {
                    std::fs::canonicalize(&resolved_path)
                        .ok()
                        .and_then(|p| self.history.audio_files.get(&p).cloned())
                })
                .or_else(|| {
                    self.history
                        .audio_clips
                        .get(&clip.id)
                        .map(|c| c.original_file().clone())
                })
                .or_else(|| {
                    AudioFile::decode(&resolved_path).ok().map(|decoded| {
                        let arc = Arc::new(decoded);
                        self.history
                            .audio_files
                            .insert(resolved_path.clone(), arc.clone());
                        arc
                    })
                });
            let Some(orig_file) = file_opt else {
                continue;
            };
            let tempo_same = (self.timeline.tempo.bpm() - tempo.bpm()).abs() < 1e-6;
            let (file, processing) = if let Some(cached) = self.history.audio_clips.get(&clip.id)
                && Arc::ptr_eq(cached.original_file(), &orig_file)
                && cached.props.pitch_semitones == clip.props.pitch_semitones
                && cached.processing.edit.same_pcm(&clip.edit)
                && (tempo_same
                    || (!clip.edit.warp.is_active(tempo.bpm())
                        && !clip.edit.warp.is_active(self.timeline.tempo.bpm())))
            {
                let mut proc = cached.processing.clone();
                proc.edit.fades = clip.edit.fades;
                proc.edit.crossfade = clip.edit.crossfade;
                proc.edit.crossfade_root = clip.edit.crossfade_root;
                (cached.file.clone(), proc)
            } else {
                match crate::audio::sample_edit::Processing::prepare_for_bpm(
                    orig_file,
                    clip.edit.clone(),
                    clip.props.pitch_semitones,
                    tempo.bpm(),
                ) {
                    Ok(pair) => pair,
                    Err(_) => continue,
                }
            };
            restored_audio.push(AudioClip {
                processing,
                id: clip.id,
                name: clip.name,
                source_path_override: (file.source_path.as_deref()
                    != Some(resolved_path.as_path()))
                .then_some(resolved_path),
                file,
                track: track_idx,
                start_beat: clip.start_beat,
                props: clip.props,
                trim_start: clip.trim_start,
                trim_len: clip.trim_len,
            });
        }

        let timing_changed =
            (self.timeline.tempo.bpm() - tempo.bpm()).abs() > 1e-6 || self.timeline.meter != meter;
        let structure_changed = self.tracks.len() != tracks.len()
            || self.tracks.iter().zip(tracks.iter()).any(|(a, b)| {
                a.id != b.id || a.kind != b.kind || a.instrument != b.instrument || a.hilo != b.hilo
            });
        let routing_changed = timing_changed
            || structure_changed
            || !restored.instruments.is_empty()
            || !restored.samplers.is_empty()
            || restored.controls.iter().any(|s| s.source.is_empty())
            || !restored.effects.is_empty();

        self.timeline.end_clip_drag();
        self.piano_roll.clear_drag();
        self.pattern_editor.roll.clear_drag();
        self.invalidate_changed_fx(&tracks);
        if !restored.effects.is_empty()
            || self.master_chain.nodes() != master_chain.nodes()
            || self.master_chain.wiring() != master_chain.wiring()
        {
            self.vst_effects.invalidate_racks();
        }
        for (id, effect) in restored.effects {
            if self
                .vst_effects
                .instances
                .get(&id)
                .is_some_and(|old| old.editor.is_open())
            {
                effect.editor.open();
            }
            self.vst_effects.instances.insert(id, effect);
        }
        self.tracks = tracks;
        for inst in restored.instruments {
            let old = if inst.id == self.vst.id {
                Some(&self.vst)
            } else {
                self.vst_instances.get(&inst.id)
            };
            if old
                .and_then(|v| v.editor())
                .is_some_and(|editor| editor.is_open())
            {
                inst.open_editor();
            }
            if inst.id == self.vst.id {
                self.vst = inst;
            } else {
                self.vst_instances.insert(inst.id, inst);
            }
        }
        self.prune_vst_instances();
        self.track_levels = levels;
        self.track_pans = pans;
        self.track_revision = self.track_revision.wrapping_add(1);
        if self.tracks.is_empty() {
            self.cursor_row = 0;
        } else {
            self.cursor_row = self.cursor_row.min(self.tracks.len() - 1);
        }
        self.selected_tracks
            .retain(|id| self.tracks.iter().any(|t| t.id == *id));

        if let Some((c_track, c_id)) = self.fx.rack_container {
            let valid = self
                .fx_chain(c_track)
                .and_then(|c| c.find(c_id))
                .and_then(FxNode::children)
                .is_some();
            if !valid {
                self.fx.rack_container = None;
            }
        }

        // Bulk restore must not select whichever clip happens to deserialize last.
        self.remember_clip_selection();
        let selection = self
            .history
            .clip_focus
            .get(&commit.frontiers)
            .cloned()
            .unwrap_or_else(|| self.timeline.clip_selection(self.cursor_row));
        self.timeline
            .replace_project_clips(midi_clips, restored_audio);
        self.timeline.restore_clip_selection(selection);

        self.pattern_editor.session = drums;

        if let Ok(pianos) = historical.pianos() {
            for state in pianos {
                if state.id == self.instrument.id() {
                    self.instrument.apply_project_state(&state);
                } else if let Some(piano) = self.piano_instances.get_mut(&state.id) {
                    piano.apply_project_state(&state);
                } else if let Ok(mut piano) = crate::instruments::Piano::restore_project(&state) {
                    piano.configure_audio(self.settings.audio.saved.clone());
                    self.piano_instances.insert(state.id, piano);
                }
            }
        }

        self.apply_history_samplers(restored.controls, restored.samplers);

        if let Ok(synths) = historical.synths() {
            for state in synths {
                if state.id == self.active_synth_id {
                    self.synth_ui.lab_preview = Default::default();
                    self.synth.params = state.params;
                    self.synth.update_live();
                } else if let Some(s) = self.synth_instances.get_mut(&state.id) {
                    s.params = state.params;
                    s.update_live();
                } else {
                    let mut synth = crate::instruments::synth::Synth::from_params(state.params);
                    synth.configure_audio(self.settings.audio.saved.clone());
                    self.synth_instances.insert(state.id, synth);
                }
            }
        }

        self.timeline.tempo = tempo;
        self.timeline.meter = meter;
        self.timeline.navigation = navigation;
        self.timeline.automation = automation;
        self.timeline.modulation = modulation;
        self.midi_mapper = MidiMapper::from_bindings(midi_bindings);
        if let Some(utility) = master_utility {
            let _ = self.utility.restore(utility);
        }
        self.master_chain = master_chain;

        if let Some(opened_id) = self.piano_roll.opened_clip.as_ref().map(|c| c.id) {
            if let Some(updated) = self
                .timeline
                .midi_clip
                .iter()
                .chain(&self.timeline.other_midi_clips)
                .find(|c| c.id == opened_id)
                .cloned()
            {
                self.piano_roll
                    .selected_notes
                    .retain(|id| updated.notes().iter().any(|n| n.id == *id));
                self.piano_roll.selected = self
                    .piano_roll
                    .selected
                    .filter(|id| updated.notes().iter().any(|n| n.id == *id))
                    .or_else(|| self.piano_roll.selected_notes.last().copied());
                self.piano_roll.opened_clip = Some(updated);
            } else {
                self.piano_roll.selected = None;
                self.piano_roll.selected_notes.clear();
                self.piano_roll.opened_clip = None;
                self.piano_roll.open = false;
            }
        }

        if structure_changed {
            self.refresh_track_layout();
        }
        self.sync_lua_component_instances();
        self.sync_vst_effects();
        self.mix_vst();
        self.apply_track_gains();
        self.publish_all_automation();
        self.publish_all_modulation();
        if routing_changed {
            self.publish_routing_edit();
        } else {
            self.publish_clip_edit();
        }
        self.sync_midi_focus();

        let (summary, signature) = self.capture_summary();
        let total = self.history.commits.len();
        self.history.cursor = index;
        self.history.current_signature = signature;
        self.history.last_summary = Some(summary);
        self.history.pending = None;
        self.history.last_check = Some(Instant::now());
        self.status_message = message.unwrap_or_else(|| {
            format!(
                "Loro time-travel: {} ({}/{total})",
                commit.message,
                index + 1
            )
        });
    }

    pub(in crate::ui) fn render_history_panel(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        if !self.history.open {
            return None;
        }
        let ds = &self.ds;
        let total = self.history.commits.len();
        let cursor = self.history.cursor;
        let can_undo = self.history.can_undo();
        let can_redo = self.history.can_redo();

        let rows: Vec<_> = self
            .history
            .commits
            .iter()
            .enumerate()
            .rev()
            .map(|(idx, commit)| {
                let is_current = idx == cursor;
                let is_future = idx > cursor;
                let stamp = format_commit_time(commit.timestamp);
                div()
                    .id(("history-entry", idx))
                    .px_2()
                    .py(px(5.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .cursor_pointer()
                    .bg(if is_current {
                        rgba((ds.cyan << 8) | 0x26)
                    } else {
                        rgba(0x00000000)
                    })
                    .border_1()
                    .border_color(if is_current {
                        rgba((ds.cyan << 8) | 0x88)
                    } else {
                        rgba(0x00000000)
                    })
                    .hover(|row| row.bg(rgba((ds.accent << 8) | 0x20)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .text_size(px(9.))
                                    .text_color(rgb(if is_current {
                                        ds.cyan
                                    } else if is_future {
                                        ds.border
                                    } else {
                                        ds.muted
                                    }))
                                    .child(if is_current { "●" } else { "○" }),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(11.))
                                    .text_color(rgb(if is_future { ds.muted } else { ds.text }))
                                    .child(commit.message.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_size(px(9.))
                                    .text_color(rgb(ds.muted))
                                    .child(format!("Δ{}", commit.ops)),
                            )
                            .child(
                                div()
                                    .font_family("monospace")
                                    .text_size(px(9.5))
                                    .text_color(rgb(ds.muted))
                                    .child(stamp),
                            ),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.jump_history(idx, None);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            })
            .collect();

        Some(
            div()
                .id("history-panel")
                .absolute()
                .top(px(ds.title_bar_height + 6.0))
                .left(px(180.0))
                .w(px(336.0))
                .max_h(px(420.0))
                .flex()
                .flex_col()
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .rounded(px(ds.radius_md))
                .shadow_lg()
                .p_2()
                .gap_2()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pb_1()
                        .border_b_1()
                        .border_color(rgb(ds.frame_border()))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .px(px(5.))
                                        .py(px(1.))
                                        .rounded(px(3.))
                                        .bg(rgba((ds.cyan << 8) | 0x24))
                                        .text_size(px(9.))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(ds.cyan))
                                        .child("LORO"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(rgb(ds.text))
                                        .child(format!(
                                            "History ({}/{total})",
                                            if total == 0 { 0 } else { cursor + 1 }
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_1()
                                .child(
                                    div()
                                        .id("history-btn-undo")
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(3.))
                                        .bg(rgba(
                                            (ds.text << 8) | if can_undo { 0x16 } else { 0x06 },
                                        ))
                                        .text_size(px(10.5))
                                        .text_color(rgb(if can_undo { ds.text } else { ds.muted }))
                                        .cursor_pointer()
                                        .child("↶")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.undo_project();
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("history-btn-redo")
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(3.))
                                        .bg(rgba(
                                            (ds.text << 8) | if can_redo { 0x16 } else { 0x06 },
                                        ))
                                        .text_size(px(10.5))
                                        .text_color(rgb(if can_redo { ds.text } else { ds.muted }))
                                        .cursor_pointer()
                                        .child("↷")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.redo_project();
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("history-btn-close")
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(3.))
                                        .bg(rgba((ds.text << 8) | 0x10))
                                        .hover(|b| b.bg(rgba((ds.danger << 8) | 0x35)))
                                        .text_size(px(10.5))
                                        .text_color(rgb(ds.text))
                                        .cursor_pointer()
                                        .child("✕")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                this.history.open = false;
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                ),
                        ),
                )
                .child(
                    div()
                        .id("history-list")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .children(rows),
                )
                .child(
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(rgb(ds.frame_border()))
                        .text_size(px(9.5))
                        .text_color(rgb(ds.muted))
                        .child("CRDT persisted in .loro · Ctrl+Z / Ctrl+Y · click to jump"),
                )
                .into_any_element(),
        )
    }
}

fn describe_change(prev: &HistorySummary, next: &HistorySummary) -> String {
    if next.tracks.len() > prev.tracks.len() {
        let added = next.tracks.len() - prev.tracks.len();
        if added == 1
            && let Some(t) = next.tracks.last()
        {
            return format!("Add track \"{}\"", t.name);
        }
        return format!("Add {added} tracks");
    }
    if next.tracks.len() < prev.tracks.len() {
        return "Delete track".into();
    }
    if prev.tempo != next.tempo {
        return format!("Tempo → {:.1} BPM", next.tempo.bpm());
    }
    if prev.meter != next.meter {
        return format!(
            "Time signature → {}/{}",
            next.meter.numerator(),
            next.meter.denominator()
        );
    }
    if prev.navigation != next.navigation {
        return if prev.navigation.markers != next.navigation.markers {
            "Edit markers".into()
        } else {
            "Adjust loop region".into()
        };
    }
    if prev.track_levels != next.track_levels || prev.track_pans != next.track_pans {
        return "Mix (volume / pan)".into();
    }
    if prev.master_utility != next.master_utility {
        return "Edit Master output".into();
    }
    if prev.automation != next.automation {
        return "Edit automation".into();
    }
    if prev.modulation != next.modulation {
        return "Edit LFO modulation".into();
    }
    if prev.midi_bindings != next.midi_bindings {
        return "Edit MIDI Learn".into();
    }
    if prev.master_chain.nodes() != next.master_chain.nodes()
        || prev.master_chain.wiring() != next.master_chain.wiring()
    {
        return "Edit Master FX".into();
    }
    if next.audio_count > prev.audio_count {
        return "Add / split audio clip".into();
    }
    if next.audio_count < prev.audio_count {
        return "Delete audio clip".into();
    }
    if next.midi_count > prev.midi_count {
        return "Add / duplicate MIDI clip".into();
    }
    if next.midi_count < prev.midi_count {
        return "Delete MIDI clip".into();
    }
    if prev.drums != next.drums {
        return "Edit drum sequencer".into();
    }
    if prev.vsts != next.vsts {
        return "Edit VST3 instrument".into();
    }
    if prev.pianos != next.pianos {
        return "Edit Hay Piano".into();
    }
    if prev.samplers != next.samplers {
        return "Edit Hay Sampler".into();
    }
    if prev.synths != next.synths {
        return "Edit Hay Synth".into();
    }
    if prev.tracks != next.tracks {
        let fx_changed = prev
            .tracks
            .iter()
            .zip(&next.tracks)
            .any(|(a, b)| a.chain.revision() != b.chain.revision());
        if fx_changed {
            return "Edit FX chain".into();
        }
        return "Edit tracks (mute / solo / sends / order)".into();
    }
    if prev.midi_clips != next.midi_clips {
        let prev_notes: usize = prev.midi_clips.iter().map(|c| c.notes().len()).sum();
        let next_notes: usize = next.midi_clips.iter().map(|c| c.notes().len()).sum();
        if next_notes > prev_notes {
            let added = next_notes - prev_notes;
            return if added == 1 {
                "Add note".into()
            } else {
                format!("Add {added} notes")
            };
        }
        if next_notes < prev_notes {
            let removed = prev_notes - next_notes;
            return if removed == 1 {
                "Delete note".into()
            } else {
                format!("Delete {removed} notes")
            };
        }
        return "Edit notes / MIDI clips".into();
    }
    "Edit audio clips".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        fx::{FxEdit, FxKind, FxPlacement},
        midi_map::{MidiBindTarget, MidiBinding, MidiSource},
        modulation::{LfoRate, LfoShape},
        track::{Track, TrackKind},
    };

    #[test]
    fn consecutive_rack_moves_keep_individual_undo_steps() {
        let doc = ProjectDoc::new("Rack order").unwrap();
        let mut track = Track::new("Piano", TrackKind::Audio);
        let first = FxNode::new("A", FxKind::SerialChain { children: vec![] });
        let second = FxNode::new("B", FxKind::SerialChain { children: vec![] });
        let (a, b) = (first.id, second.id);
        track.chain = FxChain::restore(vec![first, second]).unwrap();
        doc.reconcile_tracks(std::slice::from_ref(&track)).unwrap();
        doc.commit_change("Insert", 100);
        for place in [FxPlacement::Before(a), FxPlacement::After(a)] {
            track.chain.apply(FxEdit::Move(b, place)).unwrap();
            doc.reconcile_tracks(std::slice::from_ref(&track)).unwrap();
            doc.commit_change("FX · Move", 101);
        }
        let commits = doc.history_commits(3);
        assert_eq!(commits.len(), 3);
        for (commit, expected) in commits.iter().zip([[a, b], [b, a], [a, b]]) {
            let state = doc.checkout_commit(&commit.frontiers).unwrap();
            let fx = state.fx_chain(track.id).unwrap();
            assert_eq!(
                fx.nodes().iter().map(|node| node.id).collect::<Vec<_>>(),
                expected
            );
        }
    }

    #[test]
    fn master_cable_changes_survive_history_with_the_same_devices_and_revision() {
        use elevate::musical::fx::wiring::Wiring;
        let doc = ProjectDoc::new("Master cables").unwrap();
        let node = FxNode::new("FX", FxKind::SerialChain { children: vec![] });
        let mut master = FxChain::restore(vec![node]).unwrap();
        for (i, links) in [Wiring::serial(&[(2, 2)]), Wiring::default()]
            .into_iter()
            .enumerate()
        {
            master.apply(FxEdit::Wiring(Some(links))).unwrap();
            doc.set_master_chain(&master).unwrap();
            doc.commit_change(
                if i == 0 { "Connect" } else { "Disconnect" },
                100 + i as i64,
            );
        }
        let commits = doc.history_commits(2);
        let load = |index: usize| {
            doc.checkout_commit(&commits[index].frontiers)
                .unwrap()
                .master_chain()
                .unwrap()
        };
        let connected = load(0);
        let silent = load(1);
        assert_eq!(connected.nodes(), silent.nodes());
        assert_eq!(connected.revision(), silent.revision());
        assert_ne!(connected.wiring(), silent.wiring());
        let fingerprint = |chain: &FxChain| {
            let mut h = DefaultHasher::new();
            hash_master_fx(chain, &mut h);
            h.finish()
        };
        assert_ne!(fingerprint(&connected), fingerprint(&silent));
    }

    #[test]
    fn copy_project_doc_state_preserves_lfo_midi_learn_utility_and_fx_mode_across_time_travel() {
        let doc = ProjectDoc::new("undo-test").unwrap();
        let mut t1 = Track::new("Lead", TrackKind::Audio);
        let container = FxNode::new(
            "Container",
            FxKind::SerialChain {
                children: Vec::new(),
            },
        );
        let container_id = container.id;
        t1.chain
            .apply(FxEdit::Insert(container, FxPlacement::Inside(None)))
            .unwrap();
        doc.reconcile_tracks(std::slice::from_ref(&t1)).unwrap();
        doc.commit_change("Initial", 100);

        // Commit 2: enable Parallel mode + LFO + MIDI Learn + Master Utility.
        t1.chain
            .apply(FxEdit::SetParallel(container_id, true))
            .unwrap();
        let mut modulation = ModulationMatrix::default();
        let _lfo_id = modulation
            .add_lfo(None, LfoShape::Triangle, LfoRate::default())
            .unwrap();
        let bindings = vec![MidiBinding {
            source: MidiSource::Cc(74),
            target: MidiBindTarget::TrackVolume(t1.id),
            min: 0.0,
            max: 1.0,
        }];
        let mut util = UtilityState::default();
        util.gain = 0.5;
        doc.reconcile_tracks(std::slice::from_ref(&t1)).unwrap();
        doc.set_modulation(&modulation).unwrap();
        doc.set_midi_bindings(&bindings).unwrap();
        doc.set_master_utility(util).unwrap();
        doc.commit_change("Edit FX + LFO + MIDI Learn", 200);

        let commits = doc.history_commits(16);
        assert_eq!(commits.len(), 2);

        // Time-travel to commit 0 (initial state) and copy to target doc (simulates branching).
        let past = doc.checkout_commit(&commits[0].frontiers).unwrap();
        let (past_tracks, _) = past.materialize_midi_session().unwrap();
        assert!(matches!(
            past_tracks[0].chain.find(container_id).unwrap().kind,
            FxKind::SerialChain { .. }
        ));
        assert!(past.modulation().unwrap().lfos.is_empty());

        // Time-travel to commit 1 and verify full copy via `copy_project_doc_state`.
        let edited = doc.checkout_commit(&commits[1].frontiers).unwrap();
        let clone_doc = ProjectDoc::new("branch").unwrap();
        copy_project_doc_state(&edited, &clone_doc).unwrap();
        let (restored_tracks, _) = clone_doc.materialize_midi_session().unwrap();
        assert!(matches!(
            restored_tracks[0].chain.find(container_id).unwrap().kind,
            FxKind::ParallelChain { .. }
        ));
        assert_eq!(clone_doc.modulation().unwrap().lfos.len(), 1);
        assert_eq!(
            clone_doc.midi_bindings().unwrap().unwrap_or_default().len(),
            1
        );
        assert!((clone_doc.master_utility().unwrap().gain - 0.5).abs() < 1e-5);
    }

    #[test]
    fn history_keeps_each_instrument_chunk_when_branching() {
        let doc = ProjectDoc::new("VST3 history").unwrap();
        let mut track = Track::new("Keys", TrackKind::Synth);
        let id = elevate::musical::model::InstrumentId::fresh();
        track.instrument = Some(id);
        doc.reconcile_tracks(&[track]).unwrap();
        let mut vst = elevate::project::ProjectVstInstrument {
            id,
            name: "Keys".into(),
            bundle: "Keys.vst3".into(),
            class_id: "A".repeat(32),
            preset: elevate::musical::fx::VstPreset::new(vec![1, 2]).unwrap(),
        };
        doc.set_vst_instruments(std::slice::from_ref(&vst)).unwrap();
        doc.commit_change("First", 100);
        vst.preset = elevate::musical::fx::VstPreset::new(vec![3, 4]).unwrap();
        doc.set_vst_instruments(&[vst]).unwrap();
        doc.commit_change("Second", 200);
        let commits = doc.history_commits(16);
        let branch = ProjectDoc::new("Branch").unwrap();
        for (entry, expected) in commits.iter().zip([[1, 2], [3, 4]]) {
            let past = doc.checkout_commit(&entry.frontiers).unwrap();
            copy_project_doc_state(&past, &branch).unwrap();
            let restored = branch.vst_instruments().unwrap();
            assert_eq!(restored[0].id, id);
            assert_eq!(restored[0].preset.bytes(), &expected);
        }
        assert_eq!(commits.len(), 2);
    }

    #[test]
    fn branching_from_past_commit_prunes_discarded_redo_history_linearly() {
        use elevate::musical::{clip::MidiClip, model::Pattern, time::Tick};

        let mut doc = ProjectDoc::new("linear-undo").unwrap();
        let track = Track::new("Piano", TrackKind::Synth);
        doc.reconcile_tracks(std::slice::from_ref(&track)).unwrap();
        let mut clip = MidiClip::new("Piano", 0, 0.0, Pattern::new(Tick(1920)).unwrap());
        doc.reconcile_session_clips(std::slice::from_ref(&clip), &[])
            .unwrap();
        doc.commit_change("Start", 10);

        let instr = elevate::musical::model::InstrumentId(1);
        clip.edit_pattern(|p| p.add_note(instr, Tick(0), Tick(480), 60, 100))
            .unwrap();
        doc.reconcile_session_clips(std::slice::from_ref(&clip), &[])
            .unwrap();
        doc.commit_change("Note 1", 20);

        clip.edit_pattern(|p| p.add_note(instr, Tick(480), Tick(480), 62, 100))
            .unwrap();
        doc.reconcile_session_clips(std::slice::from_ref(&clip), &[])
            .unwrap();
        doc.commit_change("Note 2", 30);

        clip.edit_pattern(|p| p.add_note(instr, Tick(960), Tick(480), 64, 100))
            .unwrap();
        doc.reconcile_session_clips(std::slice::from_ref(&clip), &[])
            .unwrap();
        doc.commit_change("Note 3", 40);

        let commits = doc.history_commits(32);
        assert_eq!(commits.len(), 4);

        // Undo 2 steps to "Note 1" (cursor = 1) and branch by adding a new note.
        doc = doc.checkout_commit(&commits[1].frontiers).unwrap();
        let (_, mut restored) = doc.materialize_midi_session().unwrap();
        assert_eq!(restored[0].notes().len(), 1);
        restored[0]
            .edit_pattern(|p| p.add_note(instr, Tick(1440), Tick(480), 67, 100))
            .unwrap();
        doc.reconcile_session_clips(&restored, &[]).unwrap();
        doc.commit_change("Note 4", 50);

        let linear = doc.history_commits(32);
        let labels: Vec<&str> = linear.iter().map(|c| c.message.as_str()).collect();
        assert_eq!(labels, vec!["Start", "Note 1", "Note 4"]);
    }
}
