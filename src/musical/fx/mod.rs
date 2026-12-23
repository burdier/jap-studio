//! Editable per-track topology. Stable identities; no UI, DSP, or open devices.
mod bands;
pub mod cabinet;
mod edit;
mod preset;
pub mod wiring;
use super::track::TrackDevice;
pub use bands::Band;
pub use edit::{FxEdit, FxPlacement};
pub use preset::VstPreset;
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FxId(pub u64);
static NEXT_FX_ID: AtomicU64 = AtomicU64::new(1);
impl FxId {
    fn fresh() -> Self {
        loop {
            let id = NEXT_FX_ID.fetch_add(1, Ordering::Relaxed);
            if super::edit_ids::accepts(id) {
                return Self(id);
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum FxKind {
    Effect {
        plugin_id: TrackDevice,
        parameters: BTreeMap<u32, f32>,
    },
    Crossover {
        hz: u16,
        branches: Vec<FxNode>,
    },
    SerialChain {
        children: Vec<FxNode>,
    },
    /// Each node is a branch: a single effect or a chain, possibly nested.
    /// Branches receive the same input and their outputs are summed without normalization.
    ParallelChain {
        branches: Vec<FxNode>,
    },
}
/// Post-FX level of a branch, in tenths of a dB; minimum equals silence.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BranchMix {
    pub db10: i16,
    pub solo: bool,
}
impl BranchMix {
    pub const MIN: i16 = -800;
    pub const MAX: i16 = 60;

    pub fn gain(self, any_solo: bool) -> f32 {
        if self.db10 == Self::MIN || (any_solo && !self.solo) {
            return 0.;
        }
        10f32.powf(f32::from(self.db10) / 200.)
    }
}
/// External detection source (sidechain) for native compressors and VST3 effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SidechainSource {
    Track(super::track::TrackId),
    Drums,
}
#[derive(Debug, Clone, PartialEq)]
pub struct FxNode {
    pub id: FxId,
    pub name: String,
    pub enabled: bool,
    pub branch_mix: BranchMix,
    /// Fixed main output correction in tenths of a dB, before the branch fader.
    pub output_db10: i16,
    pub cabinet_ir: Option<cabinet::CabinetImpulse>,
    pub vst_preset: Option<VstPreset>,
    /// Versioned, inert graph data. Native compilation belongs to the component runtime.
    pub dsp_patch: Option<String>,
    pub sidechain: Option<SidechainSource>,
    pub kind: FxKind,
}
impl FxNode {
    pub const OUTPUT_MIN: i16 = -240;
    pub const OUTPUT_MAX: i16 = 120;

    pub fn output_gain(&self) -> f32 {
        if self.output_db10 == 0 {
            1.
        } else {
            10f32.powf(f32::from(self.output_db10) / 200.)
        }
    }

    pub fn new(name: impl Into<String>, kind: FxKind) -> Self {
        Self {
            id: FxId::fresh(),
            name: name.into(),
            enabled: true,
            branch_mix: BranchMix::default(),
            output_db10: 0,
            cabinet_ir: None,
            vst_preset: None,
            dsp_patch: None,
            sidechain: None,
            kind,
        }
    }
    pub fn children(&self) -> Option<&[FxNode]> {
        match &self.kind {
            FxKind::Effect { .. } => None,
            FxKind::SerialChain { children } => Some(children),
            FxKind::ParallelChain { branches } | FxKind::Crossover { branches, .. } => {
                Some(branches)
            }
        }
    }
    fn children_mut(&mut self) -> Option<&mut Vec<FxNode>> {
        match &mut self.kind {
            FxKind::Effect { .. } => None,
            FxKind::SerialChain { children } => Some(children),
            FxKind::ParallelChain { branches } | FxKind::Crossover { branches, .. } => {
                Some(branches)
            }
        }
    }
    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.id = FxId::fresh();
        if let Some(children) = copy.children_mut() {
            for child in children {
                *child = child.duplicate();
            }
        }
        copy
    }
    pub fn find(&self, id: FxId) -> Option<&Self> {
        if self.id == id {
            return Some(self);
        }
        self.children()?.iter().find_map(|child| child.find(id))
    }
    fn find_mut(&mut self, id: FxId) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.children_mut()?
            .iter_mut()
            .find_map(|child| child.find_mut(id))
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct FxChain {
    wiring: Option<wiring::Wiring>,
    nodes: Vec<FxNode>,
    revision: u64,
}
impl Default for FxChain {
    fn default() -> Self {
        Self::new()
    }
}
impl FxChain {
    /// Restores a persisted chain and reserves its IDs for future insertions.
    pub fn restore(nodes: Vec<FxNode>) -> Result<Self, String> {
        let mut ids = std::collections::HashSet::new();
        edit::validate(&nodes, 0, &mut ids)?;
        if let Some(max) = ids.iter().map(|id| id.0).max() {
            let next = max.checked_add(1).ok_or("FX IDs exhausted")?;
            NEXT_FX_ID.fetch_max(next, Ordering::Relaxed);
        }
        Ok(Self {
            nodes,
            revision: 0,
            wiring: None,
        })
    }
    pub const fn new() -> Self {
        Self {
            wiring: None,
            nodes: Vec::new(),
            revision: 0,
        }
    }
    pub fn wiring(&self) -> Option<&wiring::Wiring> {
        self.wiring.as_ref()
    }
    pub fn nodes(&self) -> &[FxNode] {
        &self.nodes
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// A preset or alternate slot has its own edit counter. The live rack
    /// caches by owner and revision, so advance the owner's counter on swap.
    pub fn replace_with(&mut self, mut incoming: Self) {
        incoming.revision = self.revision.wrapping_add(1);
        *self = incoming;
    }
    pub fn find(&self, id: FxId) -> Option<&FxNode> {
        self.nodes.iter().find_map(|node| node.find(id))
    }
    pub fn duplicate(&self) -> Self {
        Self {
            wiring: self.wiring.clone(),
            nodes: self.nodes.iter().map(FxNode::duplicate).collect(),
            revision: 0,
        }
    }
    pub fn set_vst_preset(&mut self, id: FxId, preset: VstPreset) {
        if let Some(node) = self.nodes.iter_mut().find_map(|n| n.find_mut(id)) {
            node.vst_preset = Some(preset);
        }
    }
    pub fn insertion_after(&self, id: Option<FxId>) -> FxPlacement {
        match id.and_then(|id| self.find(id)) {
            Some(node) if node.children().is_some() => FxPlacement::Inside(Some(node.id)),
            Some(node) => FxPlacement::After(node.id),
            None => FxPlacement::Inside(None),
        }
    }
}
