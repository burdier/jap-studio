//! Portapapeles, duplicado, borrado múltiple y separación a pista nueva para clips Audio y MIDI.
use super::{DawApp, timeline::DragKind};
use elevate::musical::{
    clip::ClipId,
    track::{TrackEdit, TrackId, edit_tracks},
};

impl DawApp {
    fn selected_audio_ids(&self) -> Vec<ClipId> {
        if !self.timeline.selected_audio.is_empty() {
            return self.timeline.selected_audio.clone();
        }
        self.timeline
            .clip
            .as_ref()
            .filter(|c| Some(c.id) == self.timeline.focused_audio && self.cursor_row == c.track)
            .map(|c| vec![c.id])
            .unwrap_or_default()
    }

    /// Copia o corta toda la selección activa (MIDI, Audio o mixta).
    pub(in crate::ui) fn copy_arrangement_selection(&mut self, cut: bool) {
        let mut midi_ids = self.timeline.selected_midi.clone();
        let mut audio_ids = self.selected_audio_ids();
        if midi_ids.is_empty() && audio_ids.is_empty() {
            match self.clip_kind_at_cursor() {
                Some(DragKind::Midi) => {
                    if let Some(c) = &self.timeline.midi_clip {
                        midi_ids.push(c.id);
                    }
                }
                Some(DragKind::Audio) => {
                    if let Some(c) = &self.timeline.clip {
                        audio_ids.push(c.id);
                    }
                }
                None => return,
            }
        }
        let midi_board: Vec<_> = self
            .timeline
            .midi_clips()
            .filter(|clip| midi_ids.contains(&clip.id))
            .filter_map(|clip| {
                self.tracks
                    .get(clip.track)
                    .map(|track| (track.id, clip.clone()))
            })
            .collect();
        let audio_board: Vec<_> = self
            .timeline
            .clip
            .iter()
            .chain(&self.timeline.other_audio_clips)
            .filter(|clip| audio_ids.contains(&clip.id))
            .filter_map(|clip| {
                self.tracks
                    .get(clip.track)
                    .map(|track| (track.id, clip.clone()))
            })
            .collect();
        let total = midi_board.len() + audio_board.len();
        if total == 0 {
            return;
        }
        if cut {
            let any_locked = midi_board.iter().any(|(_, c)| c.props.locked)
                || audio_board.iter().any(|(_, c)| c.props.locked);
            if any_locked {
                self.status_message = "La selección contiene clips bloqueados".into();
                return;
            }
            if !midi_ids.is_empty() && !self.remove_arrangement_midi(&midi_ids) {
                return;
            }
            if !audio_ids.is_empty() {
                self.remove_arrangement_audio(&audio_ids);
            }
        }
        self.timeline.midi_clipboard = midi_board;
        self.timeline.audio_clipboard = audio_board;
        self.status_message = format!(
            "{total} {} {}",
            if total == 1 { "clip" } else { "clips" },
            if cut { "cortados" } else { "copiados" }
        );
    }

    /// Pega los clips de Audio y/o MIDI del portapapeles en el cursor manteniendo su separación relativa.
    pub(in crate::ui) fn paste_arrangement_selection(&mut self) {
        let first = self
            .timeline
            .midi_clipboard
            .iter()
            .map(|(_, c)| c.start_beat)
            .chain(
                self.timeline
                    .audio_clipboard
                    .iter()
                    .map(|(_, c)| c.start_beat),
            )
            .reduce(f64::min);
        let Some(first) = first else {
            return;
        };
        let fallback_track = self
            .track_accepts_clips(self.cursor_row)
            .then_some(self.cursor_row);
        let resolve_track = |track_id: TrackId| {
            self.tracks
                .iter()
                .position(|entry| entry.id == track_id && entry.accepts_clips())
                .or(fallback_track)
        };
        let beat = self.timeline.edit_beat();
        let midi_copies = self
            .timeline
            .midi_clipboard
            .iter()
            .map(|(track, clip)| {
                let mut copy = clip.duplicate();
                copy.track = resolve_track(*track)?;
                copy.start_beat = (beat + (clip.start_beat - first)).max(0.0);
                Some(copy)
            })
            .collect::<Option<Vec<_>>>();
        let audio_copies = self
            .timeline
            .audio_clipboard
            .iter()
            .map(|(track, clip)| {
                let mut copy = clip.duplicate();
                copy.track = resolve_track(*track)?;
                copy.start_beat = (beat + (clip.start_beat - first)).max(0.0);
                Some(copy)
            })
            .collect::<Option<Vec<_>>>();
        let (Some(midi_copies), Some(audio_copies)) = (midi_copies, audio_copies) else {
            self.status_message = "Selecciona una pista de audio/MIDI válida para pegar".into();
            return;
        };
        let total = midi_copies.len() + audio_copies.len();
        if total == 0 {
            return;
        }
        self.stop_audio();
        let mut new_audio_ids = Vec::with_capacity(audio_copies.len());
        for copy in audio_copies {
            new_audio_ids.push(copy.id);
            self.timeline.insert_audio_clip(copy);
        }
        let pasted_midi = !midi_copies.is_empty();
        if pasted_midi {
            self.timeline.insert_midi_batch(midi_copies);
            self.reconcile_arrangement_midi_focus();
        } else {
            self.timeline.selected_midi.clear();
        }
        self.timeline.selected_audio = new_audio_ids;
        self.timeline.overlap.clear_selection();
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.status_message = format!(
            "{total} {} pegados",
            if total == 1 { "clip" } else { "clips" }
        );
    }

    /// Duplica toda la selección activa (MIDI, Audio o mixta) justo a continuación.
    pub(in crate::ui) fn duplicate_arrangement_selection(&mut self) {
        let mut midi_ids = self.timeline.selected_midi.clone();
        let mut audio_ids = self.selected_audio_ids();
        if midi_ids.is_empty() && audio_ids.is_empty() {
            match self.clip_kind_at_cursor() {
                Some(DragKind::Midi) => {
                    if let Some(c) = &self.timeline.midi_clip {
                        midi_ids.push(c.id);
                    }
                }
                Some(DragKind::Audio) => {
                    if let Some(c) = &self.timeline.clip {
                        audio_ids.push(c.id);
                    }
                }
                None => return,
            }
        }
        if audio_ids.is_empty() {
            self.duplicate_arrangement_midi(&midi_ids);
            return;
        }
        let bpm = self.timeline.tempo.bpm();
        let first = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| c.start_beat)
            .chain(
                self.timeline
                    .clip
                    .iter()
                    .chain(&self.timeline.other_audio_clips)
                    .filter(|c| audio_ids.contains(&c.id))
                    .map(|c| c.start_beat),
            )
            .reduce(f64::min);
        let last = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| c.end_beat())
            .chain(
                self.timeline
                    .clip
                    .iter()
                    .chain(&self.timeline.other_audio_clips)
                    .filter(|c| audio_ids.contains(&c.id))
                    .map(|c| c.end_beat(bpm)),
            )
            .reduce(f64::max);
        let (Some(first), Some(last)) = (first, last) else {
            return;
        };
        let span = (last - first).max(0.25);
        let audio_copies: Vec<_> = self
            .timeline
            .clip
            .iter()
            .chain(&self.timeline.other_audio_clips)
            .filter(|c| audio_ids.contains(&c.id))
            .map(|c| {
                let mut copy = c.duplicate();
                copy.start_beat = c.start_beat + span;
                copy
            })
            .collect();
        let midi_copies: Vec<_> = self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id))
            .map(|c| {
                let mut copy = c.duplicate();
                copy.start_beat = c.start_beat + span;
                copy
            })
            .collect();
        let total = audio_copies.len() + midi_copies.len();
        if total == 0 {
            return;
        }
        self.stop_audio();
        let mut new_audio_ids = Vec::with_capacity(audio_copies.len());
        for copy in audio_copies {
            new_audio_ids.push(copy.id);
            self.timeline.insert_audio_clip(copy);
        }
        if !midi_copies.is_empty() {
            self.timeline.insert_midi_batch(midi_copies);
            self.reconcile_arrangement_midi_focus();
        } else {
            self.timeline.selected_midi.clear();
        }
        self.timeline.selected_audio = new_audio_ids;
        self.timeline.overlap.clear_selection();
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.status_message = format!(
            "{total} {} duplicados",
            if total == 1 { "clip" } else { "clips" }
        );
    }

    /// Elimina todos los clips seleccionados (MIDI, Audio o mixtos) respetando bloqueos.
    pub(in crate::ui) fn delete_arrangement_selection(&mut self) -> bool {
        let midi_ids = self.timeline.selected_midi.clone();
        let audio_ids = self.selected_audio_ids();
        if midi_ids.is_empty() && audio_ids.is_empty() {
            return false;
        }
        let any_locked = self
            .timeline
            .midi_clips()
            .any(|c| midi_ids.contains(&c.id) && c.props.locked)
            || self
                .timeline
                .clip
                .iter()
                .chain(&self.timeline.other_audio_clips)
                .any(|c| audio_ids.contains(&c.id) && c.props.locked);
        if any_locked {
            self.status_message = "La selección contiene clips bloqueados".into();
            return true;
        }
        let mut removed = 0usize;
        if !midi_ids.is_empty()
            && let Ok(n) = self.timeline.delete_selected_midi(&midi_ids)
        {
            removed += n;
            self.reconcile_arrangement_midi_focus();
        }
        if !audio_ids.is_empty() {
            removed += self.remove_arrangement_audio(&audio_ids);
        }
        if removed > 0 {
            self.timeline.mark_history_dirty();
            self.publish_clip_edit();
            self.status_message = format!(
                "{removed} {} eliminados",
                if removed == 1 { "clip" } else { "clips" }
            );
        }
        removed > 0
    }

    pub(in crate::ui) fn remove_arrangement_audio(&mut self, ids: &[ClipId]) -> usize {
        let before = self.timeline.clip.iter().count() + self.timeline.other_audio_clips.len();
        self.timeline
            .other_audio_clips
            .retain(|c| !ids.contains(&c.id) || c.props.locked);
        if self
            .timeline
            .clip
            .as_ref()
            .is_some_and(|c| ids.contains(&c.id) && !c.props.locked)
        {
            self.timeline.clip = self.timeline.other_audio_clips.pop();
        }
        self.timeline.selected_audio.retain(|id| {
            self.timeline
                .clip
                .iter()
                .chain(&self.timeline.other_audio_clips)
                .any(|c| c.id == *id)
        });
        if self
            .timeline
            .focused_audio
            .is_some_and(|id| ids.contains(&id))
        {
            self.timeline.focused_audio = None;
        }
        self.timeline.overlap.clear_selection();
        let after = self.timeline.clip.iter().count() + self.timeline.other_audio_clips.len();
        before.saturating_sub(after)
    }

    /// Mueve los clips indicados a una pista raíz nueva. Si `only_grouped` es `true`,
    /// solo extrae clips que vivan dentro de un Grupo; si es `false`, también separa clips
    /// de capas Z (`Z2`/`Z3`) o de la última pista hacia una pista nueva.
    pub(in crate::ui) fn extract_clip_ids_to_new_track(
        &mut self,
        audio_ids: &[ClipId],
        midi_ids: &[ClipId],
        only_grouped: bool,
    ) {
        let mut source_track_ids: Vec<TrackId> = Vec::new();
        for clip in self
            .timeline
            .clip
            .iter()
            .chain(&self.timeline.other_audio_clips)
            .filter(|c| audio_ids.contains(&c.id) && !c.props.locked)
        {
            if let Some(track) = self.tracks.get(clip.track)
                && (!only_grouped || track.parent.is_some())
                && !source_track_ids.contains(&track.id)
            {
                source_track_ids.push(track.id);
            }
        }
        for clip in self
            .timeline
            .midi_clips()
            .filter(|c| midi_ids.contains(&c.id) && !c.props.locked)
        {
            if let Some(track) = self.tracks.get(clip.track)
                && (!only_grouped || track.parent.is_some())
                && !source_track_ids.contains(&track.id)
            {
                source_track_ids.push(track.id);
            }
        }
        if source_track_ids.is_empty() {
            return;
        }
        let mut new_track_ids = Vec::new();
        let mut extracted_count = 0usize;
        for src_id in source_track_ids {
            let Some(src_index) = self.tracks.iter().position(|t| t.id == src_id) else {
                continue;
            };
            let Ok((tracks, sources)) =
                edit_tracks(&self.tracks, &[src_id], TrackEdit::Insert, src_index)
            else {
                continue;
            };
            let Some(new_index) = sources.iter().position(Option::is_none) else {
                continue;
            };
            let new_id = tracks[new_index].id;
            let levels = sources
                .iter()
                .map(|source| source.map_or(75, |i| self.track_levels[i]))
                .collect();
            let pans = sources
                .iter()
                .map(|source| source.map_or(50, |i| self.track_pans[i]))
                .collect();
            self.commit_track_plan(
                tracks,
                sources,
                levels,
                pans,
                vec![src_id],
                true,
                false,
                None,
            );
            let Some(updated_src) = self.tracks.iter().position(|t| t.id == src_id) else {
                continue;
            };
            let Some(updated_dest) = self.tracks.iter().position(|t| t.id == new_id) else {
                continue;
            };
            for clip in self
                .timeline
                .clip
                .iter_mut()
                .chain(&mut self.timeline.other_audio_clips)
                .filter(|c| audio_ids.contains(&c.id) && !c.props.locked && c.track == updated_src)
            {
                clip.track = updated_dest;
                extracted_count += 1;
            }
            for clip in self
                .timeline
                .midi_clips_mut()
                .filter(|c| midi_ids.contains(&c.id) && !c.props.locked && c.track == updated_src)
            {
                clip.track = updated_dest;
                extracted_count += 1;
            }
            new_track_ids.push(new_id);
        }
        if extracted_count > 0 {
            if let Some(&last_id) = new_track_ids.last()
                && let Some(idx) = self.tracks.iter().position(|t| t.id == last_id)
            {
                self.cursor_row = idx;
                self.selected_tracks = new_track_ids;
                self.track_anchor = Some(last_id);
                self.sync_midi_focus();
            }
            self.timeline.mark_history_dirty();
            self.publish_clip_edit();
            self.status_message = match (only_grouped, extracted_count) {
                (true, 1) => "Clip sacado del grupo a una pista nueva".into(),
                (true, n) => format!("{n} clips sacados del grupo"),
                (false, 1) => "Clip separado a una pista nueva".into(),
                (false, n) => format!("{n} clips separados a pistas nuevas"),
            };
        }
    }

    pub(in crate::ui) fn separate_active_clips_to_new_track(&mut self, kind: DragKind) {
        if self.active_clip_props(kind).is_some_and(|p| p.locked) {
            self.status_message = "🔒 Clip bloqueado".into();
            return;
        }
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        self.extract_clip_ids_to_new_track(&audio_ids, &midi_ids, false);
    }
}
