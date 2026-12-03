//! Encapsulación de los clips de audio del Arrangement (`clip` activo + `other_audio_clips`).
use super::Timeline;
use crate::audio::AudioClip;
use elevate::musical::clip::ClipId;

impl Timeline {
    /// Todos los clips de audio del Arrangement: el activo + el resto.
    pub(in crate::ui) fn audio_clips(&self) -> impl Iterator<Item = &AudioClip> + Clone {
        self.clip.iter().chain(&self.other_audio_clips)
    }

    /// Todos los clips de audio del Arrangement con acceso mutable.
    pub(in crate::ui) fn audio_clips_mut(&mut self) -> impl Iterator<Item = &mut AudioClip> {
        self.clip.iter_mut().chain(&mut self.other_audio_clips)
    }

    pub(in crate::ui) fn active_audio(&self) -> Option<&AudioClip> {
        self.clip.as_ref()
    }

    pub(in crate::ui) fn active_audio_mut(&mut self) -> Option<&mut AudioClip> {
        self.clip.as_mut()
    }

    pub(in crate::ui) fn has_active_audio(&self) -> bool {
        self.clip.is_some()
    }

    pub(in crate::ui) fn audio_clip_count(&self) -> usize {
        usize::from(self.clip.is_some()) + self.other_audio_clips.len()
    }

    pub(in crate::ui) fn clear_audio_clips(&mut self) {
        self.clip = None;
        self.other_audio_clips.clear();
    }

    /// Promueve a activo el último clip secundario que cumpla `predicate` (orden Z superior).
    pub(in crate::ui) fn activate_other_audio_matching(
        &mut self,
        mut predicate: impl FnMut(&AudioClip, f64) -> bool,
    ) -> bool {
        let bpm = self.tempo.bpm();
        if let Some(index) = self
            .other_audio_clips
            .iter()
            .rposition(|clip| predicate(clip, bpm))
        {
            let clip = self.other_audio_clips.remove(index);
            self.insert_audio_clip(clip);
            true
        } else {
            false
        }
    }

    /// Elimina los clips de audio en `ids` salvo los bloqueados, promoviendo otro si es necesario.
    pub(in crate::ui) fn remove_unlocked_audio_clips(&mut self, ids: &[ClipId]) -> usize {
        let before = self.audio_clip_count();
        self.other_audio_clips
            .retain(|c| !ids.contains(&c.id) || c.props.locked);
        if self
            .clip
            .as_ref()
            .is_some_and(|c| ids.contains(&c.id) && !c.props.locked)
        {
            self.clip = self.other_audio_clips.pop();
        }
        before.saturating_sub(self.audio_clip_count())
    }

    /// Elimina todos los clips de audio incluidos en `ids`.
    pub(in crate::ui) fn remove_audio_clips_by_ids(&mut self, ids: &[ClipId]) {
        if self.clip.as_ref().is_some_and(|c| ids.contains(&c.id)) {
            self.clip = None;
        }
        self.other_audio_clips.retain(|c| !ids.contains(&c.id));
    }

    /// Depura `selected_audio` para conservar solo IDs existentes en el Timeline.
    pub(in crate::ui) fn retain_existing_selected_audio(&mut self) {
        let clip = &self.clip;
        let others = &self.other_audio_clips;
        self.selected_audio
            .retain(|id| clip.iter().chain(others).any(|c| c.id == *id));
    }

    /// Elimina un clip de audio por su identificador numérico (p. ej. desde MCP).
    pub(in crate::ui) fn remove_audio_clip_by_value(&mut self, clip_id: u64) -> bool {
        if self.clip.as_ref().is_some_and(|c| c.id.value() == clip_id) {
            self.clip = self.other_audio_clips.pop();
            return true;
        }
        if let Some(pos) = self
            .other_audio_clips
            .iter()
            .position(|c| c.id.value() == clip_id)
        {
            self.other_audio_clips.remove(pos);
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioFile;
    use elevate::musical::clip::ClipProps;
    use std::sync::Arc;

    fn test_audio_clip(track: usize, start_beat: f64, locked: bool) -> AudioClip {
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

    #[test]
    fn remove_unlocked_audio_clips_ignores_locked_and_returns_exact_count() {
        let mut timeline = Timeline::new(32.0);
        let unlocked = test_audio_clip(0, 0.0, false);
        let locked = test_audio_clip(0, 4.0, true);
        let unlocked_id = unlocked.id;
        let locked_id = locked.id;

        timeline.insert_audio_clip(unlocked);
        timeline.insert_audio_clip(locked);

        // Intentar borrar el bloqueado devuelve 0 y lo conserva.
        assert_eq!(timeline.remove_unlocked_audio_clips(&[locked_id]), 0);
        assert_eq!(timeline.active_audio().map(|c| c.id), Some(locked_id));
        assert_eq!(timeline.audio_clip_count(), 2);

        // Borrar ambos elimina solo el desbloqueado y devuelve 1.
        assert_eq!(
            timeline.remove_unlocked_audio_clips(&[locked_id, unlocked_id]),
            1
        );
        assert_eq!(timeline.audio_clip_count(), 1);
        assert_eq!(timeline.active_audio().map(|c| c.id), Some(locked_id));
    }
}
