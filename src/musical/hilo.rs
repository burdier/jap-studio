//! Musical plan for a Thread. Child tracks are branches with stable IDs.
//! Their fixed route has event input, instrument, child FX, and audio output.
use super::{
    model::InstrumentId,
    track::{HiloMode, Track, TrackId, TrackKind},
};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortType {
    Events,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HiloBranchKind {
    Instrument(InstrumentId),
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiloBranch {
    pub track: TrackId,
    pub kind: HiloBranchKind,
    pub input: PortType,
    pub output: PortType,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HiloPlan {
    pub group: TrackId,
    pub mode: HiloMode,
    pub branches: Vec<HiloBranch>,
}

impl HiloPlan {
    /// Compiles the route outside the callback. The visible order of child tracks
    /// determines round-robin order; the single-level group model prevents cycles.
    pub fn compile(tracks: &[Track], group: TrackId, mode: HiloMode) -> Result<Self, String> {
        let parent = tracks
            .iter()
            .find(|track| track.id == group)
            .ok_or("Nonexistent Thread group")?;
        if parent.kind != TrackKind::Group || parent.parent.is_some() || parent.instrument.is_some()
        {
            return Err("Thread container must be a root group without an instrument".into());
        }
        let mut ids = HashSet::new();
        let mut branches = Vec::new();
        for child in tracks.iter().filter(|track| track.parent == Some(group)) {
            if child.kind == TrackKind::Group {
                return Err("Invalid Thread branch or duplicate instrument".into());
            }
            let kind = if let Some(instrument) = child.instrument {
                if !ids.insert(instrument) {
                    return Err("Invalid Thread branch or duplicate instrument".into());
                }
                HiloBranchKind::Instrument(instrument)
            } else {
                HiloBranchKind::Audio
            };
            branches.push(HiloBranch {
                track: child.id,
                kind,
                input: if matches!(kind, HiloBranchKind::Audio) {
                    PortType::Audio
                } else {
                    PortType::Events
                },
                output: PortType::Audio,
            });
        }
        if ids.len() < 2 {
            return Err("Thread requires at least two child tracks with instruments".into());
        }
        Ok(Self {
            group,
            mode,
            branches,
        })
    }

    pub fn branch_index(&self, track: TrackId) -> Option<usize> {
        self.branches
            .iter()
            .filter(|branch| matches!(branch.kind, HiloBranchKind::Instrument(_)))
            .position(|branch| branch.track == track)
    }

    pub fn instruments(&self) -> impl Iterator<Item = InstrumentId> + '_ {
        self.branches.iter().filter_map(|branch| match branch.kind {
            HiloBranchKind::Instrument(id) => Some(id),
            HiloBranchKind::Audio => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::track::{TrackEdit, edit_tracks};

    #[test]
    fn fixed_route_has_typed_ports_and_rejects_invalid_branches() {
        let group = Track::new("Thread", TrackKind::Group);
        let mut first = Track::new("A", TrackKind::Synth);
        first.parent = Some(group.id);
        first.instrument = Some(InstrumentId(1));
        let mut second = Track::new("B", TrackKind::Synth);
        second.parent = Some(group.id);
        second.instrument = Some(InstrumentId(2));
        let mut audio = Track::new("WAV", TrackKind::Audio);
        audio.parent = Some(group.id);
        let tracks = [group.clone(), first.clone(), second.clone(), audio.clone()];
        let plan = HiloPlan::compile(&tracks, group.id, HiloMode::RoundRobin).unwrap();
        assert_eq!(plan.branch_index(second.id), Some(1));
        assert_eq!(plan.branches[2].kind, HiloBranchKind::Audio);
        assert_eq!(plan.branches[2].input, PortType::Audio);
        assert_eq!(
            plan.instruments().collect::<Vec<_>>(),
            vec![InstrumentId(1), InstrumentId(2)]
        );
        second.instrument = first.instrument;
        assert!(HiloPlan::compile(&[group, first, second, audio], plan.group, plan.mode).is_err());
        assert_eq!(plan.branches.len(), 3);
    }

    #[test]
    fn removing_a_branch_keeps_the_rule_targeting_the_other_instruments() {
        let mut group = Track::new("Thread", TrackKind::Group);
        group.hilo = Some(HiloMode::RoundRobin);
        group.weave_rule = crate::musical::weave::WeaveRule::parse_steps("1,3,2,3").unwrap();
        let group_id = group.id;
        let mut tracks = vec![group];
        for n in 1..=3 {
            let mut child = Track::new(format!("Branch {n}"), TrackKind::Synth);
            child.parent = Some(group_id);
            child.instrument = Some(InstrumentId(n));
            tracks.push(child);
        }
        let (after, _) = edit_tracks(&tracks, &[tracks[2].id], TrackEdit::Delete, 2).unwrap();
        assert_eq!(after[0].weave_rule.as_ref().unwrap().steps(), &[0, 1, 1]);
        assert_eq!(after[2].id, tracks[3].id);
    }

    #[test]
    fn removing_a_required_branch_rejects_the_edit_and_preserves_the_route() {
        let mut group = Track::new("Thread", TrackKind::Group);
        group.hilo = Some(HiloMode::Layer);
        let mut first = Track::new("A", TrackKind::Synth);
        first.parent = Some(group.id);
        first.instrument = Some(InstrumentId(41));
        let mut second = Track::new("B", TrackKind::Synth);
        second.parent = Some(group.id);
        second.instrument = Some(InstrumentId(42));
        let tracks = vec![group.clone(), first, second.clone()];
        assert!(edit_tracks(&tracks, &[second.id], TrackEdit::Delete, 2).is_err());
        assert_eq!(
            HiloPlan::compile(&tracks, group.id, HiloMode::Layer)
                .unwrap()
                .branches
                .len(),
            2
        );
    }
}
