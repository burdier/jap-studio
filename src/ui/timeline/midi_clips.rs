//! Clip insertion, selection, and header buttons (Audio and MIDI) in the Arrangement.
use super::{ClipBarHit, DragKind, Timeline};
use crate::audio::AudioClip;
use elevate::musical::clip::MidiClip;
use gpui::{Pixels, Point};

impl Timeline {
    fn has_clip_id(&self, id: elevate::musical::clip::ClipId) -> bool {
        self.midi_clips().any(|clip| clip.id == id) || self.audio_clips().any(|clip| clip.id == id)
    }

    pub(crate) fn insert_midi_clip(&mut self, mut clip: MidiClip) {
        if self.has_clip_id(clip.id) {
            clip.id = elevate::musical::clip::ClipId::fresh();
        }
        self.focused_audio = None;
        self.selected_midi = vec![clip.id];
        if let Some(previous) = self.midi_clip.replace(clip) {
            self.other_midi_clips.push(previous);
        }
    }

    pub(crate) fn insert_audio_clip(&mut self, mut clip: AudioClip) {
        if self.has_clip_id(clip.id) {
            clip.id = elevate::musical::clip::ClipId::fresh();
            clip.processing.edit.crossfade = None;
            clip.processing.edit.crossfade_root = None;
        }
        self.focused_audio = Some(clip.id);
        if let Some(previous) = self.clip.replace(clip) {
            self.other_audio_clips.push(previous);
        }
    }

    pub(crate) fn activate_audio_clip_at(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> bool {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) || track_height <= 0.0 {
            return false;
        }
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let y = f32::from(position.y - bounds.top());
        let Some(row) = self.row_at_y(y, track_height) else {
            return false;
        };
        let track = row.track;
        let hit = |clip: &AudioClip| {
            self.hits_layer(row, y, clip.id)
                && track == clip.track
                && beat >= clip.start_beat
                && beat < clip.end_beat(self.tempo.bpm())
        };
        if let Some(clip) = self.clip.as_ref().filter(|clip| hit(clip)) {
            self.focused_audio = Some(clip.id);
            return true;
        }
        if let Some(index) = self.other_audio_clips.iter().rposition(hit) {
            let clip = self.other_audio_clips.remove(index);
            self.insert_audio_clip(clip);
            return true;
        }
        false
    }

    pub(crate) fn activate_midi_clip_at(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> bool {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) || track_height <= 0.0 {
            return false;
        }
        let beat = self
            .viewport
            .beat_at(f64::from(f32::from(position.x - bounds.left())));
        let y = f32::from(position.y - bounds.top());
        let Some(row) = self.row_at_y(y, track_height) else {
            return false;
        };
        let track = row.track;
        let hit = |clip: &MidiClip| {
            self.hits_layer(row, y, clip.id)
                && track == clip.track
                && beat >= clip.start_beat
                && beat < clip.end_beat()
        };
        if self.midi_clip.as_ref().is_some_and(hit) {
            self.focused_audio = None;
            return true;
        }
        if let Some(index) = self.other_midi_clips.iter().rposition(hit) {
            let clip = self.other_midi_clips.remove(index);
            let selection = std::mem::take(&mut self.selected_midi);
            self.insert_midi_clip(clip);
            self.selected_midi = selection;
            return true;
        }
        false
    }

    /// Detects whether the click hit a clip's top REAPER-style pill `[ i | M | L | ⟳ ]`.
    pub(crate) fn hit_clip_bar(
        &mut self,
        position: Point<Pixels>,
        track_height: f32,
    ) -> Option<ClipBarHit> {
        let bounds = self.lanes_bounds.get();
        if !bounds.contains(&position) || track_height <= 0.0 {
            return None;
        }
        let rel_y = f32::from(position.y - bounds.top());
        let row = self.row_at_y(rel_y, track_height)?;
        if Self::in_band_lane(row, rel_y) {
            return None;
        }
        let local_y = rel_y - Self::lane_top(row, rel_y);
        // The pill starts at the top edge of the lane.
        let top = super::clip_frame::CONTROL_TOP;
        if !(top..=top + super::clip_frame::CONTROL_HEIGHT).contains(&local_y) {
            return None;
        }
        let kind = if self.activate_midi_clip_at(position, track_height) {
            DragKind::Midi
        } else if self.activate_audio_clip_at(position, track_height) {
            DragKind::Audio
        } else {
            return None;
        };
        let (start_beat, end_beat) = match kind {
            DragKind::Midi => {
                let clip = self.midi_clip.as_ref()?;
                (clip.start_beat, clip.end_beat())
            }
            DragKind::Audio => {
                let clip = self.clip.as_ref()?;
                (clip.start_beat, clip.end_beat(self.tempo.bpm()))
            }
        };
        let clip_left_x = self.viewport.x_at(start_beat).max(0.0) as f32;
        let clip_right_x = self
            .viewport
            .x_at(end_beat)
            .min(f64::from(f32::from(bounds.size.width))) as f32;
        if clip_right_x - clip_left_x < super::clip_frame::CONTROLS_MIN_WIDTH {
            return None;
        }
        let click_x = f32::from(position.x - bounds.left());
        let pill_offset = click_x - (clip_left_x + super::clip_frame::CONTROL_LEFT);
        if !(0.0..=super::clip_frame::CONTROL_WIDTH).contains(&pill_offset) {
            return None;
        }
        let slot = (pill_offset / super::clip_frame::CONTROL_SLOT).floor() as usize;
        Some(match slot {
            0 => ClipBarHit::Inspector(kind),
            1 => ClipBarHit::Mute(kind),
            2 => ClipBarHit::Lock(kind),
            _ => ClipBarHit::Loop(kind),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Timeline;
    use crate::audio::{AudioClip, AudioFile};
    use elevate::musical::{
        clip::{ClipId, MidiClip},
        model::Pattern,
        sample_edit::Crossfade,
        time::Tick,
    };
    use std::sync::Arc;

    #[test]
    fn inserting_duplicate_clip_id_allocates_fresh_id_and_clears_audio_crossfade() {
        let mut timeline = Timeline::new(64.0);
        let pattern = Pattern::new(Tick(960)).unwrap();
        let midi = MidiClip::new("Chord", 0, 0.0, pattern);
        let orig_midi_id = midi.id;
        timeline.insert_midi_clip(midi.clone());
        timeline.insert_midi_clip(midi);
        let midi_ids: Vec<ClipId> = timeline.midi_clips().map(|c| c.id).collect();
        assert_eq!(midi_ids.len(), 2);
        assert_ne!(midi_ids[0], midi_ids[1]);
        assert!(midi_ids.contains(&orig_midi_id));

        let mut audio = AudioClip {
            processing: Default::default(),
            id: ClipId::fresh(),
            name: "Vox".into(),
            file: Arc::new(AudioFile {
                name: "vox.wav".into(),
                source_path: None,
                sample_rate: 48_000,
                frames: vec![[0.0, 0.0]],
                peaks: vec![[0.0, 0.0]],
                max_peak: 0.0,
            }),
            source_path_override: None,
            track: 0,
            start_beat: 0.0,
            props: Default::default(),
            trim_start: 0.0,
            trim_len: None,
        };
        let orig_audio_id = audio.id;
        audio.processing.edit.crossfade = Some(Crossfade {
            from: orig_audio_id,
            center: 50,
        });
        audio.processing.edit.crossfade_root = Some(orig_audio_id);
        timeline.insert_audio_clip(audio.clone());
        timeline.insert_audio_clip(audio);
        let clips: Vec<&AudioClip> = timeline.audio_clips().collect();
        assert_eq!(clips.len(), 2);
        assert_ne!(clips[0].id, clips[1].id);
        let inserted_copy = clips
            .iter()
            .find(|c| c.id != orig_audio_id)
            .expect("freshly re-identified audio copy");
        assert_eq!(inserted_copy.processing.edit.crossfade, None);
        assert_eq!(inserted_copy.processing.edit.crossfade_root, None);
    }
}
