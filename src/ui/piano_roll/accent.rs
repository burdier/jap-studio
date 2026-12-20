//! One undo step per dynamics gesture, regardless of the number of preview plans.
use crate::ui::DawApp;
use elevate::musical::{
    clip::{ClipId, MidiClip},
    motion::{Amount, Field},
};

impl DawApp {
    fn dynamics_clip(&mut self, id: ClipId) -> Result<&mut MidiClip, String> {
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
        Ok(clip)
    }

    pub(in crate::ui) fn toggle_original(&mut self, id: ClipId) -> Result<(), String> {
        let clip = self.dynamics_clip(id)?;
        clip.motion.original = !clip.motion.original;
        let label = if clip.motion.original {
            "Original velocities"
        } else {
            "Restore dynamics"
        };
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.commit_history_now(format!("{label} · Clip {}", id.value()));
        Ok(())
    }

    pub(in crate::ui) fn change_dynamics(
        &mut self,
        id: ClipId,
        field: Field,
        value: Amount,
        dragging: bool,
    ) -> Result<(), String> {
        let clip = self.dynamics_clip(id)?;
        if clip.amount(field) == value && !clip.motion.original {
            return Ok(());
        }
        clip.motion.original = false;
        clip.set_amount(field, value);
        self.timeline.mark_history_dirty();
        if dragging {
            self.piano_roll.accent_drag = Some((id, field));
            self.publish_roll_preview();
        } else {
            self.publish_clip_edit();
            self.commit_dynamics(id, field);
        }
        Ok(())
    }

    pub(in crate::ui) fn finish_dynamics(&mut self) {
        if let Some((id, field)) = self.piano_roll.accent_drag.take() {
            if self.file_playback.is_some() {
                self.publish_clip_edit();
            }
            self.commit_dynamics(id, field);
        }
    }

    fn commit_dynamics(&mut self, id: ClipId, field: Field) {
        // Distinct labels prevent Loro merging a drag with the following bypass.
        let Some(clip) = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|clip| clip.id == id)
        else {
            return;
        };
        let setting = clip.amount(field);
        let action = if setting.active() {
            "Dynamics"
        } else {
            "Bypass"
        };
        self.commit_history_now(format!(
            "{action} {field:?} {}% · Clip {}",
            setting.percent(),
            id.value()
        ));
    }
}
