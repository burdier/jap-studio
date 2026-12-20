//! One undo step per fader drag, regardless of how many plans were previewed.
use crate::ui::DawApp;
use elevate::musical::{chord_accent::ChordAccent, clip::ClipId};

impl DawApp {
    pub(in crate::ui) fn change_chord_accent(
        &mut self,
        id: ClipId,
        value: ChordAccent,
        dragging: bool,
    ) -> Result<(), String> {
        let clip = self
            .timeline
            .midi_clip
            .as_mut()
            .filter(|clip| clip.id == id)
            .ok_or("Select a MIDI clip")?;
        if clip.props.locked {
            return Err("Clip locked".into());
        }
        if clip.drum_target.is_some() {
            return Err("Choose a pitched MIDI clip".into());
        }
        if clip.chord_accent == value {
            return Ok(());
        }
        clip.chord_accent = value;
        self.timeline.mark_history_dirty();
        if dragging {
            self.piano_roll.accent_drag = Some(id);
            self.publish_roll_preview();
        } else {
            self.publish_clip_edit();
            self.commit_chord_accent(id);
        }
        Ok(())
    }

    pub(in crate::ui) fn finish_chord_accent(&mut self) {
        if let Some(id) = self.piano_roll.accent_drag.take() {
            if self.file_playback.is_some() {
                self.publish_clip_edit();
            }
            self.commit_chord_accent(id);
        }
    }

    fn commit_chord_accent(&mut self, id: ClipId) {
        // Loro may merge consecutive single-field writes with the same label.
        // Keep a bypass and the preceding drag independently undoable.
        let Some(clip) = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|clip| clip.id == id)
        else {
            return;
        };
        let setting = clip.chord_accent;
        let action = if setting.active() {
            "Chord accent"
        } else {
            "Bypass chord accent"
        };
        self.commit_history_now(format!(
            "{action} {}% · Clip {}",
            setting.percent(),
            id.value()
        ));
    }
}
