//! Track the musical target by clip ID, independently of paint order.
use super::Timeline;
use elevate::musical::clip::ClipId;

#[derive(Clone, Default)]
pub(in crate::ui) struct ClipSelection {
    audio: Vec<ClipId>,
    midi: Vec<ClipId>,
    focused: Option<ClipId>,
    active_midi: Option<ClipId>,
}

impl Timeline {
    pub(in crate::ui) fn single_focused_audio(&self, cursor_row: usize) -> Option<ClipId> {
        if !self.selected_audio.is_empty()
            || !self.selected_midi.is_empty()
            || self.time_selection.is_some()
            || self.keyboard_track_target.is_some()
        {
            return None;
        }
        let clip = self.active_audio()?;
        (self.focused_audio == Some(clip.id) && clip.track == cursor_row).then_some(clip.id)
    }

    pub(in crate::ui) fn clip_selection(&self, cursor_row: usize) -> ClipSelection {
        ClipSelection {
            audio: self.selected_audio.clone(),
            midi: self.selected_midi.clone(),
            focused: self
                .focused_audio
                .filter(|id| self.selected_audio.contains(id))
                .or_else(|| self.single_focused_audio(cursor_row)),
            active_midi: self.midi_clip.as_ref().map(|c| c.id),
        }
    }

    pub(in crate::ui) fn restore_clip_selection(&mut self, mut selection: ClipSelection) {
        self.pending_narrow_selection = None;
        self.keyboard_track_target = None;
        self.time_selection = None;
        self.hover_clip = None;
        self.overlap.clear_selection();
        selection
            .audio
            .retain(|id| self.audio_clips().any(|c| c.id == *id));
        selection
            .midi
            .retain(|id| self.midi_clips().any(|c| c.id == *id));
        self.selected_audio = selection.audio;
        self.selected_midi = selection.midi;
        self.focused_audio = None;
        if let Some(id) = selection
            .focused
            .or_else(|| self.selected_audio.first().copied())
        {
            self.activate_audio_clip_by_id(id, true);
        }
        if let Some(id) = selection
            .active_midi
            .filter(|id| self.selected_midi.is_empty() || self.selected_midi.contains(id))
            .or_else(|| self.selected_midi.first().copied())
        {
            self.focus_midi_clip(id);
        }
    }
}

impl Timeline {
    /// The first and second halves often have the same name. Show the bounds
    /// before the name so even a truncated title identifies the intended edit.
    pub(in crate::ui) fn edit_target_label(&self, cursor_row: usize) -> Option<String> {
        use crate::ui::time_grid::musical::beat_label;
        if self.keyboard_track_target.is_some() {
            return None;
        }
        let position = |beat| beat_label(beat, self.meter);
        if let Some((start, end)) = self.settled_selection() {
            let (s, e) = super::loop_beats((start, end));
            return Some(format!("↔  {} – {}", position(s), position(e)));
        }
        let a = self.selected_audio.len();
        let m = self.selected_midi.len();
        if a + m > 1 {
            return Some(match (a, m) {
                (0, _) => format!("MIDI × {m}"),
                (_, 0) => format!("Audio × {a}"),
                _ => format!("Audio × {a}  ·  MIDI × {m}"),
            });
        }
        let (kind, start, end, name, locked) = if let Some(id) = self.selected_midi.first() {
            let c = self.midi_clips().find(|c| c.id == *id)?;
            (
                "MIDI",
                c.start_beat,
                c.end_beat(),
                c.name.as_str(),
                c.props.locked,
            )
        } else {
            let id = self
                .selected_audio
                .first()
                .copied()
                .or_else(|| self.single_focused_audio(cursor_row))?;
            let c = self.audio_clips().find(|c| c.id == id)?;
            (
                "Audio",
                c.start_beat,
                c.end_beat(self.tempo.bpm()),
                c.name.as_str(),
                c.props.locked,
            )
        };
        let lock = if locked { " · L" } else { "" };
        Some(format!(
            "{kind}{lock}  ·  {} – {}  ·  {name}",
            position(start),
            position(end)
        ))
    }
}
