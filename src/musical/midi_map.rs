//! Real-time MIDI mapping (`MidiMapper`) and `MIDI Learn` system by stable IDs.
//! Satisfies principles #4 (Real mapping) and #5 (Actions) without depending on GPUI or CPAL.
use super::{fx::FxId, midi::MidiMessage, model::InstrumentId, track::TrackId};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidiSource {
    Cc(u8),
    Note(u8),
}

impl MidiSource {
    pub fn label(self) -> String {
        match self {
            Self::Cc(cc) => format!("CC{cc}"),
            Self::Note(note) => format!("Note {note}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidiAction {
    PlayToggle,
    Stop,
    RecordToggle,
    CaptureMidi,
    NextBank,
    PrevBank,
    NextPreset,
    PrevPreset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MidiBindTarget {
    TrackVolume(TrackId),
    TrackPan(TrackId),
    TrackSend {
        track: TrackId,
        target: TrackId,
    },
    MasterGain,
    /// Index into `piano_params::SPECS`.
    InstrumentParam(u8),
    /// Rack effect parameter (Lua/Hay FX or VST3 FX) by stable identity.
    FxParam {
        track: TrackId,
        fx: FxId,
        param: u32,
    },
    /// VST3 instrument parameter by stable identity.
    VstInstrumentParam {
        instrument: InstrumentId,
        param: u32,
    },
    Action(MidiAction),
}

impl MidiBindTarget {
    pub fn label(self) -> String {
        match self {
            Self::TrackVolume(id) => format!("Track #{} · Volume", id.0),
            Self::TrackPan(id) => format!("Track #{} · Pan", id.0),
            Self::TrackSend { track, target } => {
                format!("Track #{} · Send → #{}", track.0, target.0)
            }
            Self::MasterGain => "Master Volume".into(),
            Self::InstrumentParam(idx) => format!("Parameter #{idx}"),
            Self::FxParam { fx, param, .. } => format!("FX #{} · Param #{param}", fx.0),
            Self::VstInstrumentParam { instrument, param } => {
                format!("VST3 #{} · Param #{param}", instrument.0)
            }
            Self::Action(action) => format!("Action {action:?}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MidiBinding {
    pub source: MidiSource,
    pub target: MidiBindTarget,
    pub min: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MappedEffect {
    /// Normalized fraction `0.0..=1.0` ready to apply to the target parameter.
    SetNormalized {
        target: MidiBindTarget,
        fraction: f32,
    },
    TriggerAction(MidiAction),
    Learned {
        source: MidiSource,
        target: MidiBindTarget,
    },
}

#[derive(Debug, Clone)]
pub struct MidiMapper {
    learn_mode: bool,
    armed_target: Option<MidiBindTarget>,
    bindings: Vec<MidiBinding>,
}

impl Default for MidiMapper {
    fn default() -> Self {
        Self::new()
    }
}

impl MidiMapper {
    pub fn from_bindings(bindings: Vec<MidiBinding>) -> Self {
        Self {
            learn_mode: false,
            armed_target: None,
            bindings,
        }
    }

    /// Removes orphaned bindings when a track, FX, or instrument is deleted.
    /// Because stable IDs are used, reordering or inserting tracks preserves all bindings intact.
    pub fn prune_orphans(
        &mut self,
        valid_tracks: &HashSet<TrackId>,
        valid_fx: &HashSet<FxId>,
        valid_instruments: &HashSet<InstrumentId>,
    ) {
        let keep = |target: MidiBindTarget| match target {
            MidiBindTarget::TrackVolume(id) | MidiBindTarget::TrackPan(id) => {
                valid_tracks.contains(&id)
            }
            MidiBindTarget::TrackSend { track, target } => {
                valid_tracks.contains(&track) && valid_tracks.contains(&target)
            }
            MidiBindTarget::FxParam { track, fx, .. } => {
                (track == super::track::MASTER_TRACK_ID || valid_tracks.contains(&track))
                    && valid_fx.contains(&fx)
            }
            MidiBindTarget::VstInstrumentParam { instrument, .. } => {
                valid_instruments.contains(&instrument)
            }
            MidiBindTarget::MasterGain
            | MidiBindTarget::InstrumentParam(_)
            | MidiBindTarget::Action(_) => true,
        };
        if let Some(armed) = self.armed_target
            && !keep(armed)
        {
            self.armed_target = None;
        }
        self.bindings.retain(|binding| keep(binding.target));
    }

    pub fn new() -> Self {
        // Standard MIDI 1.0 mappings to instrument parameters (ordered per SPECS):
        // 1=Volume(CC7), 2=Expression(CC11), 3=Pan(CC10), 4=Modulation(CC1),
        // 5=ReverbSend(CC91), 6=ChorusSend(CC93), 7=Sustain(CC64)
        let defaults = [(7, 1), (11, 2), (10, 3), (1, 4), (91, 5), (93, 6), (64, 7)];
        let bindings = defaults
            .into_iter()
            .map(|(cc, param_idx)| MidiBinding {
                source: MidiSource::Cc(cc),
                target: MidiBindTarget::InstrumentParam(param_idx),
                min: 0.0,
                max: 1.0,
            })
            .collect();
        Self {
            learn_mode: false,
            armed_target: None,
            bindings,
        }
    }

    pub fn learn_mode(&self) -> bool {
        self.learn_mode
    }

    pub fn set_learn_mode(&mut self, enabled: bool) {
        self.learn_mode = enabled;
        if !enabled {
            self.armed_target = None;
        }
    }

    pub fn toggle_learn_mode(&mut self) -> bool {
        self.set_learn_mode(!self.learn_mode);
        self.learn_mode
    }

    pub fn armed_target(&self) -> Option<MidiBindTarget> {
        self.armed_target
    }

    /// Selects a control (knob, slider, or button) to learn the next MIDI CC/note.
    pub fn arm_target(&mut self, target: MidiBindTarget) {
        self.learn_mode = true;
        self.armed_target = Some(target);
    }

    pub fn bindings(&self) -> &[MidiBinding] {
        &self.bindings
    }

    pub fn source_for(&self, target: MidiBindTarget) -> Option<MidiSource> {
        self.bindings
            .iter()
            .find(|b| b.target == target)
            .map(|b| b.source)
    }

    pub fn bind(&mut self, source: MidiSource, target: MidiBindTarget) {
        self.bindings.retain(|b| b.target != target);
        self.bindings.push(MidiBinding {
            source,
            target,
            min: 0.0,
            max: 1.0,
        });
    }

    /// Move a single cable, preserving its controller range and any sibling mappings.
    pub fn move_binding(
        &mut self,
        old: MidiSource,
        prev: MidiBindTarget,
        source: MidiSource,
        target: MidiBindTarget,
    ) -> bool {
        let Some(&binding) = self
            .bindings
            .iter()
            .find(|b| b.target == prev && b.source == old)
        else {
            return false;
        };
        if prev != target && self.source_for(target) == Some(source) {
            return false;
        }
        self.bindings
            .retain(|b| b.target != prev && b.target != target);
        self.bindings.push(MidiBinding {
            source,
            target,
            ..binding
        });
        true
    }

    pub fn unbind(&mut self, target: MidiBindTarget) -> bool {
        let before = self.bindings.len();
        self.bindings.retain(|b| b.target != target);
        self.bindings.len() != before
    }

    pub fn remove_at(&mut self, index: usize) -> Option<MidiBinding> {
        if index < self.bindings.len() {
            Some(self.bindings.remove(index))
        } else {
            None
        }
    }

    pub fn set_range(&mut self, index: usize, min: f32, max: f32) -> bool {
        let Some(binding) = self.bindings.get_mut(index) else {
            return false;
        };
        if !min.is_finite() || !max.is_finite() {
            return false;
        }
        binding.min = min.clamp(0.0, 1.0);
        binding.max = max.clamp(0.0, 1.0);
        true
    }

    pub fn invert_range(&mut self, index: usize) -> bool {
        let Some(binding) = self.bindings.get_mut(index) else {
            return false;
        };
        std::mem::swap(&mut binding.min, &mut binding.max);
        true
    }

    pub fn clear_all(&mut self) {
        self.bindings.clear();
        self.armed_target = None;
        self.learn_mode = false;
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::new();
    }

    /// Evaluates an incoming MIDI message. If a target is armed in Learn mode,
    /// binds the source to the target; otherwise, triggers all mapped targets (1-to-N).
    pub fn process(&mut self, message: MidiMessage) -> Vec<MappedEffect> {
        let (source, raw_fraction, is_trigger) = match message {
            MidiMessage::ControlChange { cc, value } => (
                MidiSource::Cc(cc),
                (f32::from(value) / 127.0).clamp(0.0, 1.0),
                value >= 64,
            ),
            MidiMessage::NoteOn { note, velocity } if velocity > 0 => (
                MidiSource::Note(note),
                (f32::from(velocity) / 127.0).clamp(0.0, 1.0),
                true,
            ),
            _ => return Vec::new(),
        };

        if let Some(target) = self.armed_target.take() {
            self.bind(source, target);
            self.learn_mode = false;
            return vec![MappedEffect::Learned { source, target }];
        }

        let mut effects = Vec::new();
        for binding in &self.bindings {
            if binding.source == source {
                match binding.target {
                    MidiBindTarget::Action(action) => {
                        if is_trigger {
                            effects.push(MappedEffect::TriggerAction(action));
                        }
                    }
                    target => {
                        let fraction = binding.min + raw_fraction * (binding.max - binding.min);
                        effects.push(MappedEffect::SetNormalized {
                            target,
                            fraction: fraction.clamp(0.0, 1.0),
                        });
                    }
                }
            }
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_one_controller_branch_preserves_inversion_and_siblings() {
        let mut mapper = MidiMapper::from_bindings(vec![]);
        let a = MidiBindTarget::TrackVolume(TrackId(1));
        let b = MidiBindTarget::TrackVolume(TrackId(2));
        let c = MidiBindTarget::TrackVolume(TrackId(3));
        let src = MidiSource::Cc(21);
        let other = MidiSource::Cc(22);
        mapper.bind(src, a);
        mapper.bind(src, b);
        mapper.set_range(0, 0.9, 0.3);
        assert!(mapper.move_binding(src, a, src, c));
        assert_eq!(mapper.source_for(a), None);
        assert_eq!(mapper.source_for(b), Some(src));
        assert_eq!(mapper.source_for(c), Some(src));
        assert!(mapper.move_binding(src, c, other, c));
        assert_eq!(
            mapper.bindings()[1],
            MidiBinding {
                source: other,
                target: c,
                min: 0.9,
                max: 0.3
            }
        );
        assert!(!mapper.move_binding(src, c, src, a));
        assert_eq!(mapper.source_for(c), Some(other));
    }

    #[test]
    fn midi_learn_binds_cc_to_track_volume_and_scales_value() {
        let mut mapper = MidiMapper::new();
        let target = MidiBindTarget::TrackVolume(TrackId(7));
        mapper.arm_target(target);
        assert!(mapper.learn_mode());
        assert_eq!(mapper.armed_target(), Some(target));

        let learned = mapper.process(MidiMessage::ControlChange { cc: 21, value: 64 });
        assert_eq!(
            learned,
            vec![MappedEffect::Learned {
                source: MidiSource::Cc(21),
                target
            }]
        );
        assert!(!mapper.learn_mode());
        assert_eq!(mapper.source_for(target), Some(MidiSource::Cc(21)));

        let effects = mapper.process(MidiMessage::ControlChange { cc: 21, value: 127 });
        assert_eq!(
            effects,
            vec![MappedEffect::SetNormalized {
                target,
                fraction: 1.0
            }]
        );
    }

    #[test]
    fn stable_ids_support_fx_vst3_send_and_prune_only_removed_targets() {
        let mut mapper = MidiMapper::from_bindings(Vec::new());
        let fx_target = MidiBindTarget::FxParam {
            track: TrackId(1),
            fx: FxId(42),
            param: 7,
        };
        let vst_target = MidiBindTarget::VstInstrumentParam {
            instrument: InstrumentId(9),
            param: 1200,
        };
        let send_target = MidiBindTarget::TrackSend {
            track: TrackId(1),
            target: TrackId(2),
        };
        mapper.bind(MidiSource::Cc(14), fx_target);
        mapper.bind(MidiSource::Cc(15), vst_target);
        mapper.bind(MidiSource::Cc(16), send_target);

        let tracks = HashSet::from([TrackId(1)]);
        let fx = HashSet::from([FxId(42)]);
        let instruments = HashSet::from([InstrumentId(9)]);
        mapper.prune_orphans(&tracks, &fx, &instruments);

        assert_eq!(mapper.source_for(fx_target), Some(MidiSource::Cc(14)));
        assert_eq!(mapper.source_for(vst_target), Some(MidiSource::Cc(15)));
        // Return bus #2 was deleted -> its orphaned send is cleaned up automatically.
        assert_eq!(mapper.source_for(send_target), None);
    }

    #[test]
    fn range_scaling_inversion_and_selective_removal_work() {
        let mut mapper = MidiMapper::from_bindings(Vec::new());
        let target = MidiBindTarget::TrackVolume(TrackId(3));
        mapper.bind(MidiSource::Cc(20), target);
        assert!(mapper.set_range(0, 0.2, 0.8));

        // Input 0 -> 0.2; input 127 -> 0.8
        assert_eq!(
            mapper.process(MidiMessage::ControlChange { cc: 20, value: 0 }),
            vec![MappedEffect::SetNormalized {
                target,
                fraction: 0.2
            }]
        );
        assert_eq!(
            mapper.process(MidiMessage::ControlChange { cc: 20, value: 127 }),
            vec![MappedEffect::SetNormalized {
                target,
                fraction: 0.8
            }]
        );

        // Invert range: 0.8 -> 0.2
        assert!(mapper.invert_range(0));
        match mapper.process(MidiMessage::ControlChange { cc: 20, value: 0 })[0] {
            MappedEffect::SetNormalized {
                target: t,
                fraction,
            } => {
                assert_eq!(t, target);
                assert!((fraction - 0.8).abs() < 1e-5);
            }
            other => panic!("expected SetNormalized, got {other:?}"),
        }
        match mapper.process(MidiMessage::ControlChange { cc: 20, value: 127 })[0] {
            MappedEffect::SetNormalized {
                target: t,
                fraction,
            } => {
                assert_eq!(t, target);
                assert!((fraction - 0.2).abs() < 1e-5);
            }
            other => panic!("expected SetNormalized, got {other:?}"),
        }

        assert!(mapper.remove_at(0).is_some());
        assert!(mapper.bindings().is_empty());
    }
}
