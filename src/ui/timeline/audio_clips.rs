//! Encapsulation of Arrangement audio clips (active `clip` + `other_audio_clips`).
use super::Timeline;
use crate::audio::AudioClip;
use elevate::musical::clip::ClipId;

impl Timeline {
    /// Duplicate a selection as an independent set. A link only follows when
    /// its source family is also copied on the same track. A split family may
    /// be copied without its original leftmost piece, so use the first new ID.
    pub(in crate::ui) fn duplicate_audio_group<'a>(
        clips: impl Iterator<Item = &'a AudioClip>,
    ) -> Vec<(ClipId, AudioClip)> {
        let mut roots = std::collections::HashMap::new();
        let mut copies = Vec::new();
        for source in clips {
            let mut copy = source.duplicate();
            let root = *roots
                .entry((source.track, source.crossfade_root()))
                .or_insert(copy.id);
            copy.processing.edit.crossfade_root = (root != copy.id).then_some(root);
            copy.processing.edit.crossfade = source.processing.edit.crossfade;
            copies.push((source.id, copy));
        }
        // The incoming clip can precede its partner in selection or paint order.
        for (_, copy) in &mut copies {
            copy.processing.edit.crossfade = copy.processing.edit.crossfade.and_then(|mut fade| {
                fade.from = *roots.get(&(copy.track, fade.from))?;
                (fade.from != copy.crossfade_root()).then_some(fade)
            });
        }
        copies
    }

    /// All audio clips in the Arrangement: the active one + the rest.
    pub(in crate::ui) fn audio_clips(&self) -> impl Iterator<Item = &AudioClip> + Clone {
        self.clip.iter().chain(&self.other_audio_clips)
    }

    /// All audio clips in the Arrangement with mutable access.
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

    /// Promotes `id` to the active audio slot (`self.clip`). When `focus` is true, also updates `focused_audio`.
    pub(in crate::ui) fn activate_audio_clip_by_id(&mut self, id: ClipId, focus: bool) -> bool {
        if self.clip.as_ref().is_some_and(|clip| clip.id == id) {
            if focus {
                self.focused_audio = Some(id);
            }
            return true;
        }
        if let Some(index) = self.other_audio_clips.iter().position(|clip| clip.id == id) {
            let clip = self.other_audio_clips.remove(index);
            if let Some(previous) = self.clip.replace(clip) {
                self.other_audio_clips.push(previous);
            }
            if focus {
                self.focused_audio = Some(id);
            }
            return true;
        }
        false
    }

    /// Mutates every audio clip matching `ids` and marks timeline history dirty when any changed.
    pub(in crate::ui) fn change_audio_clips_by_ids(
        &mut self,
        ids: &[ClipId],
        mut mutate: impl FnMut(&mut AudioClip),
    ) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let mut count = 0usize;
        for clip in self.audio_clips_mut().filter(|clip| ids.contains(&clip.id)) {
            mutate(clip);
            count += 1;
        }
        if count > 0 {
            self.mark_history_dirty();
        }
        count
    }

    /// Promotes to active the last secondary clip matching `predicate` (top Z-order).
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

    /// Removes audio clips in `ids` except locked ones, promoting another if needed.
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

    /// Removes all audio clips included in `ids`.
    pub(in crate::ui) fn remove_audio_clips_by_ids(&mut self, ids: &[ClipId]) {
        if self.clip.as_ref().is_some_and(|c| ids.contains(&c.id)) {
            self.clip = None;
        }
        self.other_audio_clips.retain(|c| !ids.contains(&c.id));
    }

    /// Prunes `selected_audio` to retain only IDs existing in the Timeline.
    pub(in crate::ui) fn retain_existing_selected_audio(&mut self) {
        let clip = &self.clip;
        let others = &self.other_audio_clips;
        self.selected_audio
            .retain(|id| clip.iter().chain(others).any(|c| c.id == *id));
    }

    /// Removes an audio clip by its numeric identifier (e.g., from MCP).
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

        // Attempting to delete the locked clip returns 0 and keeps it.
        assert_eq!(timeline.remove_unlocked_audio_clips(&[locked_id]), 0);
        assert_eq!(timeline.active_audio().map(|c| c.id), Some(locked_id));
        assert_eq!(timeline.audio_clip_count(), 2);

        // Deleting both removes only the unlocked clip and returns 1.
        assert_eq!(
            timeline.remove_unlocked_audio_clips(&[locked_id, unlocked_id]),
            1
        );
        assert_eq!(timeline.audio_clip_count(), 1);
        assert_eq!(timeline.active_audio().map(|c| c.id), Some(locked_id));
    }
}
