//! Commits an already validated structural plan; preserves state by TrackId.
use super::DawApp;
use elevate::musical::track::{Track, TrackId};

/// Child removals only: the lanes and processors of remaining tracks
/// continue using the same snapshot that started transport.
fn removed_hilo_branches(
    old: &[Track],
    new: &[Track],
    sources: &[Option<usize>],
) -> Option<Vec<TrackId>> {
    if new.len() >= old.len() || new.len() != sources.len() {
        return None;
    }
    let mut next_kept = sources.iter().zip(new).peekable();
    let mut removed = Vec::new();
    for (index, track) in old.iter().enumerate() {
        if next_kept
            .peek()
            .is_some_and(|(source, kept)| **source == Some(index) && kept.id == track.id)
        {
            next_kept.next();
        } else if track
            .parent
            .is_some_and(|parent| new.iter().any(|p| p.id == parent && p.hilo.is_some()))
        {
            removed.push(track.id);
        } else {
            return None;
        }
    }
    (next_kept.next().is_none()).then_some(removed)
}

/// Pure track additions without removing or altering existing live tracks.
fn added_tracks_only(old: &[Track], new: &[Track], sources: &[Option<usize>]) -> bool {
    if new.len() <= old.len() || new.len() != sources.len() {
        return false;
    }
    let mut seen_old = vec![false; old.len()];
    for (track, source) in new.iter().zip(sources) {
        let Some(index) = *source else {
            continue;
        };
        let Some(prev) = old.get(index) else {
            return false;
        };
        if seen_old[index] || prev != track {
            return false;
        }
        seen_old[index] = true;
    }
    seen_old.into_iter().all(|present| present)
}

impl DawApp {
    pub(in crate::ui) fn commit_track_plan(
        &mut self,
        tracks: Vec<Track>,
        sources: Vec<Option<usize>>,
        levels: Vec<i32>,
        pans: Vec<i32>,
        selected: Vec<TrackId>,
        preserve_midi: bool,
        select_new: bool,
        revision: Option<u64>,
    ) {
        // The mixer keeps its voices, racks, and buses keyed by TrackId. Visual
        // ordering only changes the indices used by the next musical plan.
        let reordered = tracks.len() == self.tracks.len()
            && tracks.len() == sources.len()
            && tracks.iter().zip(&sources).all(|(track, source)| {
                source.and_then(|index| self.tracks.get(index)) == Some(track)
            })
            && tracks
                .iter()
                .map(|track| track.id)
                .ne(self.tracks.iter().map(|track| track.id));
        let added_only = added_tracks_only(&self.tracks, &tracks, &sources);
        let active_player = revision.is_none()
            && self
                .player
                .as_ref()
                .is_some_and(|player| !player.finished() && !player.failed());
        let pending_playback = revision.is_none() && self.file_playback.is_some();
        let added_preserving_playback = (active_player || pending_playback) && added_only;
        let mut fallback_resume = None;
        let retired = if reordered || added_preserving_playback {
            0
        } else if active_player
            && self.pattern_loop_beats.is_none()
            && let Some(removed) = removed_hilo_branches(&self.tracks, &tracks, &sources)
        {
            self.player.as_ref().unwrap().retire_tracks(&removed);
            removed.len()
        } else {
            fallback_resume = self.capture_live_playback();
            self.stop_all();
            0
        };
        let playback_preserved = reordered || added_preserving_playback || retired > 0;
        if !playback_preserved && self.midi_capture.is_recording() {
            self.midi_capture.stop_recording(
                self.session_epoch
                    .elapsed()
                    .as_nanos()
                    .min(u64::MAX as u128) as u64,
                120.0,
            );
        }
        self.other_midi_captures.retain(|&(id, source_track), _| {
            source_track.is_none_or(|source_track| {
                tracks
                    .iter()
                    .any(|track| track.id == source_track && track.instrument == Some(id))
            })
        });
        self.track_control_drag = None;
        self.track_reorder_drag = None;
        self.clip_menu = None;
        self.track_menu = None;
        self.track_color_menu = None;
        self.palette.close();
        if !preserve_midi {
            self.piano_roll.open = false;
        }
        let old_cursor = self.tracks.get(self.cursor_row).map(|t| t.id);
        let original: Vec<_> = self
            .tracks
            .iter()
            .map(|old| tracks.iter().position(|t| t.id == old.id))
            .collect();
        self.timeline
            .remap_tracks_preserving_selection(&sources, &original, preserve_midi);
        self.prune_midi_bindings_for(&tracks);
        self.frozen_tracks
            .retain(|id, _| tracks.iter().any(|t| t.id == *id));
        self.fx.chain_ab.retain(|id, _| {
            *id == elevate::musical::track::MASTER_TRACK_ID || tracks.iter().any(|t| t.id == *id)
        });
        self.fx.active_ab.retain(|id, _| {
            *id == elevate::musical::track::MASTER_TRACK_ID || tracks.iter().any(|t| t.id == *id)
        });
        for (id, frozen) in &mut self.frozen_tracks {
            if let Some(pos) = tracks.iter().position(|t| t.id == *id) {
                frozen.clip.track = pos;
            }
        }
        self.track_levels = levels;
        self.track_pans = pans;
        self.ds.track_color_override = sources
            .iter()
            .map(|source| {
                source.and_then(|i| self.ds.track_color_override.get(i).copied().flatten())
            })
            .collect();
        let new_ids: Vec<_> = tracks
            .iter()
            .filter(|t| !self.tracks.iter().any(|old| old.id == t.id))
            .map(|t| t.id)
            .collect();
        self.track_presentation = tracks
            .iter()
            .zip(&sources)
            .filter_map(|(track, source)| {
                let mut view =
                    source.and_then(|i| self.track_presentation.get(&self.tracks[i].id).copied());
                // Compact only when entering a folder group; Weave preserves each track's height.
                let enters_folder_group = track.parent.is_some_and(|parent| {
                    tracks
                        .iter()
                        .any(|group| group.id == parent && group.hilo.is_none())
                }) && source.is_none_or(|i| {
                    self.tracks[i].id == track.id && self.tracks[i].parent != track.parent
                });
                if enters_folder_group {
                    view.get_or_insert_with(Default::default).height =
                        Some(super::track_layout::COMPACT_TRACK_HEIGHT);
                }
                view.map(|view| (track.id, view))
            })
            .collect();
        self.tracks = tracks;
        self.prepare_missing_track_lua_components();
        if self
            .timeline
            .sample_editor
            .id
            .is_some_and(|id| !self.timeline.audio_clips().any(|c| c.id == id))
        {
            self.timeline.sample_editor.silence();
            self.timeline.sample_editor.id = None;
            self.timeline.sample_editor.draft = None;
            self.timeline.sample_editor.selection = None;
            self.timeline.sample_editor.zoom = None;
            self.timeline.sample_editor.anchor = None;
            self.timeline.sample_editor.chords = None;
            self.timeline.sample_editor.tuning = None;
        }
        if let Some(opened_id) = self.piano_roll.opened_clip.as_ref().map(|c| c.id) {
            if let Some(live_track) = self
                .timeline
                .midi_clips()
                .find(|c| c.id == opened_id)
                .map(|c| c.track)
            {
                if let Some(clip) = &mut self.piano_roll.opened_clip {
                    clip.track = live_track;
                }
            } else {
                self.piano_roll.opened_clip = None;
                self.piano_roll.open = false;
            }
        }
        let mut valid_tracks: Vec<TrackId> = self.tracks.iter().map(|t| t.id).collect();
        valid_tracks.push(elevate::musical::track::MASTER_TRACK_ID);
        self.timeline.automation.retain_tracks(&valid_tracks);
        let valid_track_set: std::collections::HashSet<TrackId> =
            valid_tracks.iter().copied().collect();
        self.timeline
            .modulation
            .env_followers
            .retain(|env| valid_track_set.contains(&env.owner));
        for env in &mut self.timeline.modulation.env_followers {
            if let elevate::musical::env_follower::EnvInputSource::Track(tid) = env.input
                && !valid_track_set.contains(&tid)
            {
                env.input = elevate::musical::env_follower::EnvInputSource::SelfTrack;
            }
        }
        let live_mod_sources: std::collections::HashSet<_> = self
            .timeline
            .modulation
            .lfos
            .iter()
            .map(|l| l.id)
            .chain(self.timeline.modulation.env_followers.iter().map(|e| e.id))
            .collect();
        self.timeline
            .modulation
            .routes
            .retain(|r| valid_track_set.contains(&r.track) && live_mod_sources.contains(&r.source));
        let live_hilos: std::collections::HashSet<_> = self
            .tracks
            .iter()
            .filter(|track| track.hilo.is_some())
            .map(|track| track.id)
            .collect();
        for clip in self
            .timeline
            .midi_clip
            .iter_mut()
            .chain(&mut self.timeline.other_midi_clips)
        {
            if clip
                .hilo_target
                .is_some_and(|target| !live_hilos.contains(&target))
            {
                clip.hilo_target = None;
            }
        }
        let live_pianos: std::collections::HashSet<_> = self
            .tracks
            .iter()
            .filter_map(|track| track.instrument)
            .collect();
        self.piano_instances
            .retain(|id, _| live_pianos.contains(id));
        if !live_pianos.contains(&self.instrument.id()) {
            if let Some(id) = self.piano_instances.keys().copied().next() {
                self.activate_piano(id);
                self.piano_instances
                    .retain(|id, _| live_pianos.contains(id));
            }
        }
        self.midi_armed_tracks.retain(|id| {
            self.tracks.iter().any(|track| {
                track.id == *id && (track.instrument.is_some() || track.hilo.is_some())
            })
        });
        // The mixer keeps its prepared voice while processing the tail;
        // the track's audition resources leave the UI here.
        let live_samplers: std::collections::HashSet<_> = self
            .tracks
            .iter()
            .filter_map(|track| track.instrument)
            .filter(|id| self.is_sampler_id(*id))
            .collect();
        self.sampler_instances
            .retain(|id, _| live_samplers.contains(id));
        if !live_samplers.contains(&self.active_sampler_id) {
            if let Some(next) = live_samplers.iter().next().copied() {
                let removed = self.active_sampler_id;
                self.activate_sampler(next);
                self.sampler_instances.remove(&removed);
            } else {
                self.sampler = Default::default();
                self.active_sampler_id = crate::instruments::sampler::SAMPLER_ID;
            }
        }
        let live_synths: std::collections::HashSet<_> = self
            .tracks
            .iter()
            .filter_map(|track| track.instrument)
            .filter(|id| self.is_synth_id(*id))
            .collect();
        self.synth_instances
            .retain(|id, _| live_synths.contains(id));
        if !live_synths.contains(&self.active_synth_id) {
            if let Some(next) = live_synths.iter().next().copied() {
                let removed = self.active_synth_id;
                self.activate_synth(next);
                self.synth_instances.remove(&removed);
            } else {
                self.synth = Default::default();
                self.active_synth_id = crate::instruments::synth::SYNTH_ID;
                self.synth
                    .configure_audio(self.settings.audio.saved.clone());
            }
        }
        self.prune_vst_instances();
        self.selected_tracks = if new_ids.is_empty() || !select_new {
            selected
                .into_iter()
                .filter(|id| self.tracks.iter().any(|t| t.id == *id))
                .collect()
        } else {
            new_ids
        };
        self.cursor_row = self
            .selected_tracks
            .first()
            .copied()
            .or(old_cursor)
            .and_then(|id| self.tracks.iter().position(|t| t.id == id))
            .unwrap_or(self.cursor_row.min(self.tracks.len().saturating_sub(1)));
        self.track_anchor = self.tracks.get(self.cursor_row).map(|t| t.id);
        // Inserting or duplicating a child track should reveal the result.
        if let Some(parent) = self
            .tracks
            .get(self.cursor_row)
            .and_then(|track| track.parent)
        {
            if let Some(presentation) = self.track_presentation.get_mut(&parent) {
                presentation.collapsed = false;
            }
        }
        self.refresh_track_layout();
        self.reveal_track();
        self.sync_midi_focus();
        self.apply_track_gains();
        self.sync_vst_effects();
        self.publish_track_fx();
        self.track_revision = revision.unwrap_or_else(|| self.track_revision.wrapping_add(1));
        if reordered || added_preserving_playback {
            self.publish_clip_edit();
        } else if !self.tracks.is_empty()
            && (self.timeline.audio_clips().next().is_some()
                || self.timeline.midi_clips().next().is_some()
                || self.pattern_loop_beats.is_some())
        {
            self.resume_live_playback(fallback_resume);
        }
        self.status_message = if reordered
            && (self.player.is_some() || self.file_playback.is_some())
        {
            "Track reordered · playback continues".into()
        } else if added_preserving_playback {
            "Track added · playback continues".into()
        } else if retired > 0 {
            format!(
                "Branches removed: {retired} · playback continues · clip routing updates on next Play"
            )
        } else {
            format!(
                "{} tracks · Ctrl+click: multi-select · Shift+click: range",
                self.tracks.len()
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::track::TrackKind;

    #[test]
    fn added_tracks_only_accepts_pure_insertions_and_rejects_removals_or_mutations() {
        let a = Track::new("Track 1", TrackKind::Audio);
        let b = Track::new("Track 2", TrackKind::Audio);
        let c = Track::new("Track 3", TrackKind::Audio);
        let old = vec![a.clone(), b.clone()];

        // Insert `c` in the middle -> pure addition.
        assert!(added_tracks_only(
            &old,
            &[a.clone(), c.clone(), b.clone()],
            &[Some(0), None, Some(1)],
        ));

        // Removing `b` while adding `c` -> not pure addition.
        assert!(!added_tracks_only(
            &old,
            &[a.clone(), c.clone()],
            &[Some(0), None],
        ));

        // Mutating an existing track's parent -> not pure addition.
        let mut modified_b = b.clone();
        modified_b.parent = Some(a.id);
        assert!(!added_tracks_only(
            &old,
            &[a, c, modified_b],
            &[Some(0), None, Some(1)],
        ));
    }
}
