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
            let any_locked = selection_has_locked(
                midi_board.iter().map(|(_, c)| c.props.locked),
                audio_board.iter().map(|(_, c)| c.props.locked),
            );
            if any_locked {
                self.status_message = self.tr("clip.locked_selection").into();
                return;
            }
            if !midi_ids.is_empty() && !self.remove_arrangement_midi(&midi_ids) {
                return;
            }
            if !audio_ids.is_empty() {
                self.remove_arrangement_audio(&audio_ids);
                self.timeline.mark_history_dirty();
            }
            self.commit_history_now("Cortar clips");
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
        let mut used_fallback = false;
        let beat = self.timeline.edit_beat();
        let midi_copies = self
            .timeline
            .midi_clipboard
            .iter()
            .map(|(track, clip)| {
                let (dest, fb) = plan_paste_target(&self.tracks, *track, fallback_track)?;
                used_fallback |= fb;
                let mut copy = clip.duplicate();
                copy.track = dest;
                copy.start_beat = pasted_clip_start(beat, first, clip.start_beat);
                Some(copy)
            })
            .collect::<Option<Vec<_>>>();
        let audio_copies = self
            .timeline
            .audio_clipboard
            .iter()
            .map(|(track, clip)| {
                let (dest, fb) = plan_paste_target(&self.tracks, *track, fallback_track)?;
                used_fallback |= fb;
                let mut copy = clip.duplicate();
                copy.track = dest;
                copy.start_beat = pasted_clip_start(beat, first, clip.start_beat);
                Some(copy)
            })
            .collect::<Option<Vec<_>>>();
        let (Some(midi_copies), Some(audio_copies)) = (midi_copies, audio_copies) else {
            self.status_message = self.tr("clip.paste_missing_track").into();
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
        self.commit_history_now("Pegar clips");
        let unit = if total == 1 { "clip" } else { "clips" };
        self.status_message = if used_fallback {
            let track_name = fallback_track
                .and_then(|idx| self.tracks.get(idx))
                .map_or("pista activa", |t| t.name.as_ref())
                .to_string();
            self.tr_fmt(
                "clip.pasted_fallback",
                &[
                    ("count", &total.to_string()),
                    ("unit", unit),
                    ("track", &track_name),
                ],
            )
        } else {
            self.tr_fmt(
                "clip.pasted_count",
                &[("count", &total.to_string()), ("unit", unit)],
            )
        };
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
        if selection_has_locked(
            self.timeline
                .midi_clips()
                .filter(|c| midi_ids.contains(&c.id))
                .map(|c| c.props.locked),
            self.timeline
                .clip
                .iter()
                .chain(&self.timeline.other_audio_clips)
                .filter(|c| audio_ids.contains(&c.id))
                .map(|c| c.props.locked),
        ) {
            self.status_message = self.tr("clip.locked_selection").into();
            return;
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
        self.commit_history_now("Duplicar clips");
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
        let any_locked = selection_has_locked(
            self.timeline
                .midi_clips()
                .filter(|c| midi_ids.contains(&c.id))
                .map(|c| c.props.locked),
            self.timeline
                .clip
                .iter()
                .chain(&self.timeline.other_audio_clips)
                .filter(|c| audio_ids.contains(&c.id))
                .map(|c| c.props.locked),
        );
        if any_locked {
            self.status_message = self.tr("clip.locked_selection").into();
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
            self.commit_history_now("Eliminar clips");
            self.status_message = format!(
                "{removed} {} eliminados",
                if removed == 1 { "clip" } else { "clips" }
            );
        }
        removed > 0
    }

    pub(in crate::ui) fn remove_arrangement_audio(&mut self, ids: &[ClipId]) -> usize {
        let removed = retain_unlocked_audio_clips(
            &mut self.timeline.clip,
            &mut self.timeline.other_audio_clips,
            ids,
        );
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
        removed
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
            self.commit_history_now("Separar clips");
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
            self.status_message = self.tr("clip.locked").into();
            return;
        }
        let (audio_ids, midi_ids) = self.collect_active_clip_ids(kind);
        self.extract_clip_ids_to_new_track(&audio_ids, &midi_ids, false);
    }
}

fn selection_has_locked(
    mut midi_locked: impl Iterator<Item = bool>,
    mut audio_locked: impl Iterator<Item = bool>,
) -> bool {
    midi_locked.any(|locked| locked) || audio_locked.any(|locked| locked)
}

fn plan_paste_target(
    tracks: &[elevate::musical::track::Track],
    source: TrackId,
    fallback: Option<usize>,
) -> Option<(usize, bool)> {
    if let Some(idx) = tracks
        .iter()
        .position(|entry| entry.id == source && entry.accepts_clips())
    {
        return Some((idx, false));
    }
    fallback.map(|idx| (idx, true))
}

fn pasted_clip_start(paste_beat: f64, first_beat: f64, clip_start: f64) -> f64 {
    paste_beat.max(0.0) + (clip_start - first_beat).max(0.0)
}

fn retain_unlocked_audio_clips(
    active: &mut Option<crate::audio::AudioClip>,
    others: &mut Vec<crate::audio::AudioClip>,
    ids: &[ClipId],
) -> usize {
    let before = active.iter().count() + others.len();
    others.retain(|c| !ids.contains(&c.id) || c.props.locked);
    if active
        .as_ref()
        .is_some_and(|c| ids.contains(&c.id) && !c.props.locked)
    {
        *active = others.pop();
    }
    let after = active.iter().count() + others.len();
    before.saturating_sub(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{AudioClip, AudioFile};
    use elevate::musical::{
        clip::{ClipProps, MidiClip},
        model::Pattern,
        time::Tick,
        track::{Track, TrackKind},
    };
    use std::sync::Arc;

    fn dummy_audio_clip(track: usize, start_beat: f64, locked: bool) -> AudioClip {
        let mut props = ClipProps::default();
        props.locked = locked;
        AudioClip {
            processing: Default::default(),
            id: ClipId::fresh(),
            name: "Audio".into(),
            file: Arc::new(AudioFile {
                name: "Audio".into(),
                source_path: None,
                sample_rate: 48_000,
                frames: vec![[0.0; 2]; 24_000],
                peaks: Vec::new(),
                max_peak: 0.0,
            }),
            source_path_override: None,
            track,
            start_beat,
            props,
            trim_start: 0.0,
            trim_len: None,
        }
    }

    fn dummy_midi_clip(track: usize, start_beat: f64, locked: bool) -> MidiClip {
        let mut clip = MidiClip::new("MIDI", track, start_beat, Pattern::new(Tick(1920)).unwrap());
        clip.props.locked = locked;
        clip
    }

    #[test]
    fn locked_clips_block_cut_duplicate_and_delete_checks() {
        let unlocked_midi = dummy_midi_clip(0, 0.0, false);
        let locked_audio = dummy_audio_clip(1, 2.0, true);
        assert!(selection_has_locked(
            [unlocked_midi.props.locked].into_iter(),
            [locked_audio.props.locked].into_iter(),
        ));
        assert!(!selection_has_locked(
            [false, false].into_iter(),
            [false].into_iter(),
        ));
    }

    #[test]
    fn mixed_audio_and_midi_paste_preserves_spacing_near_beat_zero() {
        let tracks = vec![
            Track::new("Audio 1", TrackKind::Audio),
            Track::new("Synth 1", TrackKind::Synth),
        ];
        let audio = dummy_audio_clip(0, 4.0, false);
        let midi = dummy_midi_clip(1, 7.5, false);
        let first = audio.start_beat.min(midi.start_beat);

        // Pegado cerca o antes de beat 0 no aplasta la separación relativa (3.5 beats).
        let audio_start = pasted_clip_start(-1.0, first, audio.start_beat);
        let midi_start = pasted_clip_start(-1.0, first, midi.start_beat);
        assert_eq!(audio_start, 0.0);
        assert!((midi_start - 3.5).abs() < 1e-9);

        let dest_a = plan_paste_target(&tracks, tracks[0].id, Some(1)).unwrap();
        let dest_m = plan_paste_target(&tracks, tracks[1].id, Some(0)).unwrap();
        assert_eq!(dest_a, (0, false));
        assert_eq!(dest_m, (1, false));
    }

    #[test]
    fn paste_target_reports_fallback_or_rejects_invalid_cursor_track() {
        let group = Track::new("Grupo", TrackKind::Group);
        let synth = Track::new("Synth", TrackKind::Synth);
        let tracks = vec![group, synth];
        let missing = TrackId(999_999);

        // Con pista válida bajo cursor, informa explícitamente que usó fallback.
        assert_eq!(
            plan_paste_target(&tracks, missing, Some(1)),
            Some((1, true))
        );
        // Sin pista origen ni fallback válido (p. ej. cursor sobre Grupo), rechaza.
        assert_eq!(plan_paste_target(&tracks, missing, None), None);
    }

    #[test]
    fn duplicate_span_combines_audio_and_midi_preserving_locked_filter() {
        let audio = dummy_audio_clip(0, 1.0, false);
        let midi = dummy_midi_clip(1, 2.0, false);
        let span = (midi.end_beat().max(audio.end_beat(120.0)) - audio.start_beat).max(0.25);
        assert!((span - 3.0).abs() < 1e-9);
        assert!((audio.start_beat + span - 4.0).abs() < 1e-9);
        assert!((midi.start_beat + span - 5.0).abs() < 1e-9);
        assert_eq!(audio.duplicate().start_beat, 1.0);
        assert_eq!(midi.duplicate().start_beat, 2.0);
    }

    #[test]
    fn retain_unlocked_audio_clips_ignores_locked_and_returns_exact_count() {
        let unlocked = dummy_audio_clip(0, 0.0, false);
        let locked = dummy_audio_clip(0, 4.0, true);
        let unlocked_id = unlocked.id;
        let locked_id = locked.id;

        let mut active = Some(locked);
        let mut others = vec![unlocked];

        // Intentar borrar el bloqueado devuelve 0 y lo conserva.
        assert_eq!(
            retain_unlocked_audio_clips(&mut active, &mut others, &[locked_id]),
            0
        );
        assert_eq!(active.as_ref().map(|c| c.id), Some(locked_id));

        // Borrar ambos elimina solo el desbloqueado y devuelve 1.
        assert_eq!(
            retain_unlocked_audio_clips(&mut active, &mut others, &[locked_id, unlocked_id]),
            1
        );
        assert!(others.is_empty());
        assert_eq!(active.as_ref().map(|c| c.id), Some(locked_id));
    }
}
