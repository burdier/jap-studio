//! One undo step per dynamics gesture, regardless of the number of preview plans.
use crate::ui::DawApp;
use elevate::musical::{
    clip::{ClipId, MidiClip},
    flujo::{Control, Flujo},
    motion::{Amount, Field},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum Feel {
    Balanced,
    Gentle,
    Lyrical,
    Pulse,
    Voices,
    Chords,
}

impl Feel {
    pub const ALL: [Self; 6] = [
        Self::Balanced,
        Self::Gentle,
        Self::Lyrical,
        Self::Pulse,
        Self::Voices,
        Self::Chords,
    ];

    /// Phrase, voice balance, local accents, chord accents, in Field::ALL order.
    pub fn amounts(self) -> [u8; 4] {
        match self {
            Self::Balanced => Flujo::default().parts.map(Amount::percent),
            Self::Gentle => [48, 34, 16, 32],
            Self::Lyrical => [100, 58, 18, 38],
            Self::Pulse => [46, 38, 100, 47],
            Self::Voices => [58, 100, 28, 68],
            Self::Chords => [58, 55, 38, 100],
        }
    }

    /// Derive the highlighted choice from the current engine, including part bypass.
    pub fn current(clip: &MidiClip) -> Option<Self> {
        if clip.motion.original || clip.drum_target.is_some() {
            return None;
        }
        let parts = Field::ALL.map(|field| clip.amount(field));
        Self::ALL
            .into_iter()
            .find(|feel| parts == feel.amounts().map(Amount::new))
    }

    fn apply(self, clip: &mut MidiClip) {
        for (field, amount) in Field::ALL.into_iter().zip(self.amounts()) {
            clip.set_amount(field, Amount::new(amount));
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::ui) enum Edit {
    Engine(bool),
    Original,
    NewTake,
    Reset,
    Band,
    Advanced,
    Feel(Feel),
    Toggle(Field),
}

impl DawApp {
    pub(super) fn roll_inspector(&mut self, tab: u8) {
        if tab == 8 {
            self.open_groove_pool();
            return;
        }
        self.piano_roll.inspector_tab = tab.min(8);
        if tab == 7 {
            self.piano_roll.active_lane = super::RollLane::Velocity;
            self.piano_roll.velocities = true;
            if self.piano_roll.score.mode == super::score::Mode::Staff {
                self.piano_roll.score.mode = super::score::Mode::Both;
            }
        }
    }
    pub(super) fn edit_flujo(&mut self, edit: Edit) -> Result<(), String> {
        if matches!(edit, Edit::Advanced) {
            self.piano_roll.flow_advanced = !self.piano_roll.flow_advanced;
            return Ok(());
        }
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
        // The Classic chord control is stored separately from the other three.
        let before = (clip.motion, clip.chord_accent);
        let label: String = match edit {
            Edit::Feel(feel) => {
                feel.apply(clip);
                format!("Dynamics {feel:?}")
            }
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
                if on { "Flujo 14" } else { "Classic" }.into()
            }
            Edit::Reset => {
                clip.motion.flujo = Flujo {
                    enabled: true,
                    meter: clip.motion.flujo.meter,
                    ..Default::default()
                };
                "Reset Flujo".into()
            }
            Edit::NewTake => {
                let f = &mut clip.motion.flujo;
                f.take = f.take.wrapping_add(1);
                "New take".into()
            }
            Edit::Band | Edit::Advanced => unreachable!(),
        };
        clip.motion.original = false;
        if before == (clip.motion, clip.chord_accent) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use elevate::musical::{
        model::{InstrumentId, Pattern},
        time::{Meter, PPQ, Tick},
    };

    fn phrase() -> MidiClip {
        let mut pattern = Pattern::new(Tick(8 * PPQ)).unwrap();
        for (beat, chord) in [[36, 55, 64], [43, 59, 67], [41, 57, 72], [36, 52, 64]]
            .into_iter()
            .enumerate()
        {
            let start = 2 * beat as i64 * PPQ;
            for (pitch, duration) in chord.into_iter().zip([2 * PPQ, PPQ, PPQ / 2]) {
                pattern
                    .add_note(InstrumentId(1), Tick(start), Tick(duration), pitch, 72)
                    .unwrap();
            }
            pattern
                .add_note(
                    InstrumentId(1),
                    Tick(start + PPQ),
                    Tick(PPQ / 2),
                    chord[2] + 2,
                    72,
                )
                .unwrap();
        }
        MidiClip::new("Voices", 0, 0., pattern)
    }

    #[test]
    fn feel_preserves_each_engine_and_original_midi_through_bypass() {
        let mut clip = phrase();
        let source = clip.pattern.clone();
        let flow = Flujo {
            mix: 63,
            direction: 24,
            freedom: 39,
            take: 7,
            meter: Meter::new(3, 4).unwrap(),
            ..Default::default()
        };
        clip.motion.flujo = flow;
        assert_eq!(Feel::current(&clip), None);
        Feel::Pulse.apply(&mut clip);
        assert_eq!(clip.motion.flujo, flow);
        assert_eq!(Feel::current(&clip), Some(Feel::Pulse));
        clip.motion.flujo.enabled = true;
        assert_eq!(Feel::current(&clip), Some(Feel::Balanced));
        Feel::Lyrical.apply(&mut clip);
        assert_eq!(
            clip.motion.flujo,
            Flujo {
                enabled: true,
                parts: [100, 58, 18, 38].map(Amount::new),
                ..flow
            }
        );
        clip.set_amount(Field::Chord, Amount::new(38).toggled());
        assert_eq!(Feel::current(&clip), None);
        Feel::Lyrical.apply(&mut clip);
        assert_eq!(Feel::current(&clip), Some(Feel::Lyrical));
        clip.motion.original = true;
        assert_eq!(Feel::current(&clip), None);
        assert_eq!(clip.playback_pattern(), source);
        clip.motion.original = false;
        clip.motion.flujo.enabled = false;
        assert_eq!(Feel::current(&clip), Some(Feel::Pulse));
        clip.set_amount(Field::Global, Amount::new(45));
        assert_eq!(Feel::current(&clip), None);
        assert_eq!(clip.pattern, source);
    }

    #[test]
    fn six_feels_produce_distinct_flujo_performances_on_polyphonic_midi() {
        let mut clip = phrase();
        let source = clip.pattern.clone();
        clip.motion.flujo.enabled = true;
        let mut performances = std::collections::HashSet::new();
        for feel in Feel::ALL {
            feel.apply(&mut clip);
            let played = clip.playback_pattern();
            let velocities: Vec<_> = played.notes().iter().map(|n| n.velocity).collect();
            assert_eq!(velocities.len(), source.notes().len());
            assert!(
                performances.insert(velocities),
                "Repeated performance for {feel:?}"
            );
            assert_eq!(clip.pattern, source);
        }
    }
}
