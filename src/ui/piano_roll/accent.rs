//! One undo step per dynamics gesture, regardless of the number of preview plans.
use crate::ui::DawApp;
use elevate::musical::flujo::{Control, Flujo};
#[derive(Clone, Copy)]
pub(in crate::ui) enum Edit {
    Engine(bool),
    Original,
    NewTake,
    Reset,
    Band,
    Toggle(Field),
}
use elevate::musical::{
    clip::{ClipId, MidiClip},
    motion::{Amount, Field},
};

impl DawApp {
    pub(super) fn roll_inspector(&mut self, tab: u8) {
        self.piano_roll.inspector_tab = tab.min(7);
        if tab == 7 {
            self.piano_roll.active_lane = super::RollLane::Velocity;
            self.piano_roll.velocities = true;
            if self.piano_roll.score.mode == super::score::Mode::Staff {
                self.piano_roll.score.mode = super::score::Mode::Both;
            }
        }
    }
    pub(super) fn edit_flujo(&mut self, edit: Edit) -> Result<(), String> {
        if matches!(edit, Edit::Band) {
            self.piano_roll.show_band = !self.piano_roll.show_band;
            self.roll_inspector(7);
            return Ok(());
        }
        let id = self
            .timeline
            .midi_clip
            .as_ref()
            .ok_or("Select a MIDI clip")?
            .id;
        let meter = self.timeline.meter;
        let clip = self.dynamics_clip(id)?;
        let before = clip.motion;
        let label = match edit {
            Edit::Original => return self.toggle_original(id),
            Edit::Toggle(field) => {
                let v = clip.amount(field).toggled();
                return self.change_dynamics(id, field, v, false);
            }
            Edit::Engine(on) => {
                clip.motion.flujo.enabled = on;
                if on {
                    clip.motion.flujo.meter = clip.pattern.import_timing().meter.unwrap_or(meter);
                }
                if on { "Flujo 14" } else { "Classic" }
            }
            Edit::Reset => {
                clip.motion.flujo = Flujo {
                    enabled: true,
                    meter: clip.motion.flujo.meter,
                    ..Default::default()
                };
                "Reset Flujo"
            }
            Edit::NewTake => {
                let f = &mut clip.motion.flujo;
                f.take = f.take.wrapping_add(1);
                "New take"
            }
            Edit::Band => unreachable!(),
        };
        clip.motion.original = false;
        if before == clip.motion {
            return Ok(());
        }
        self.timeline.mark_history_dirty();
        self.publish_clip_edit();
        self.commit_history_now(format!("{label} · Clip {}", id.value()));
        Ok(())
    }
    pub(in crate::ui) fn change_flow_control(
        &mut self,
        id: ClipId,
        control: Control,
        value: u8,
        dragging: bool,
    ) -> Result<(), String> {
        if let Control::Part(field) = control {
            return self.change_dynamics(id, field, Amount::new(value), dragging);
        }
        let clip = self.dynamics_clip(id)?;
        if !clip.motion.flujo.enabled
            || (clip.motion.flujo.value(control) == value && !clip.motion.original)
        {
            return Ok(());
        }
        clip.motion.original = false;
        clip.motion.flujo.set(control, value);
        self.timeline.mark_history_dirty();
        if dragging {
            self.piano_roll.accent_drag = Some((id, control));
            self.publish_roll_preview();
        } else {
            self.publish_clip_edit();
            self.commit_dynamics(id, control);
        }
        Ok(())
    }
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
            self.piano_roll.accent_drag = Some((id, Control::Part(field)));
            self.publish_roll_preview();
        } else {
            self.publish_clip_edit();
            self.commit_dynamics(id, Control::Part(field));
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

    fn commit_dynamics(&mut self, id: ClipId, param: Control) {
        // Distinct labels prevent Loro merging a drag with the following bypass.
        let Some(clip) = self
            .timeline
            .midi_clip
            .as_ref()
            .filter(|clip| clip.id == id)
        else {
            return;
        };
        let Control::Part(field) = param else {
            let v = clip.motion.flujo.value(param);
            self.commit_history_now(format!("Flujo {param:?} {v} · Clip {}", id.value()));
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
