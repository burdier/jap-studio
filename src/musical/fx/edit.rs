//! Transactional edits: reject cycles and stale targets without losing nodes.
use super::{BranchMix, FxChain, FxId, FxKind, FxNode};

#[derive(Clone, Copy, Debug)]
pub enum FxPlacement {
    Inside(Option<FxId>),
    Before(FxId),
    After(FxId),
}
#[derive(Clone, Debug)]
pub enum FxEdit {
    Wiring(Option<super::wiring::Wiring>),
    Insert(FxNode, FxPlacement),
    Remove(FxId),
    Duplicate(FxId),
    Rename(FxId, String),
    Patch(FxId, Option<String>),
    Toggle(FxId),
    OutputTrim(FxId, i16),
    Cabinet(FxId, u8, Option<super::cabinet::CabinetImpulse>),
    BranchLevel(FxId, FxId, i16),
    BranchSolo(FxId, FxId),
    SetParallel(FxId, bool),
    Parameter(FxId, u32, f32),
    Sidechain(FxId, Option<super::SidechainSource>),
    Move(FxId, FxPlacement),
}
impl FxChain {
    pub fn apply(&mut self, edit: FxEdit) -> Result<Option<FxId>, String> {
        let mut next = self.clone();
        let selected = match edit {
            FxEdit::Wiring(w) => {
                if let Some(w) = &w {
                    w.order(next.nodes.len(), false)?;
                }
                next.wiring = w;
                None
            }
            FxEdit::Insert(node, place) => {
                let id = node.id;
                insert(&mut next.nodes, node, place)?;
                Some(id)
            }
            FxEdit::Remove(id) => {
                take(&mut next.nodes, id).ok_or("Nonexistent FX")?;
                None
            }
            FxEdit::Duplicate(id) => {
                let mut node = next.find(id).ok_or("Nonexistent FX")?.duplicate();
                node.name.push_str(" copy");
                let new_id = node.id;
                insert(&mut next.nodes, node, FxPlacement::After(id))?;
                Some(new_id)
            }
            FxEdit::Move(id, place) => {
                let target = match place {
                    FxPlacement::Inside(id) => id,
                    FxPlacement::Before(id) | FxPlacement::After(id) => Some(id),
                };
                let node = next.find(id).ok_or("Nonexistent FX")?;
                if target.is_some_and(|target| node.find(target).is_some()) {
                    return Err("Cannot move a container inside itself or its children".into());
                }
                let node = take(&mut next.nodes, id).ok_or("Nonexistent FX")?;
                insert(&mut next.nodes, node, place)?;
                Some(id)
            }
            FxEdit::Patch(id, patch) => {
                next.node_mut(id)?.dsp_patch = patch;
                Some(id)
            }
            FxEdit::Rename(id, name) => {
                let name = name.trim();
                if name.is_empty() || name.contains(['\n', '\r', '\0']) {
                    return Err("Enter a single-line name".into());
                }
                next.node_mut(id)?.name = name.into();
                Some(id)
            }
            FxEdit::Cabinet(id, model, ir) => {
                let node = next.node_mut(id)?;
                let FxKind::Effect {
                    plugin_id: super::TrackDevice::Hay { catalog_id },
                    parameters,
                } = &mut node.kind
                else {
                    return Err("Select Hey Convolver".into());
                };
                if catalog_id != super::cabinet::ID
                    || (model as usize) >= super::cabinet::MODELS.len()
                {
                    return Err("Invalid convolver preset".into());
                }
                node.cabinet_ir = ir;
                parameters.insert(0, model as f32);
                Some(id)
            }
            FxEdit::OutputTrim(id, db10) => {
                next.node_mut(id)?.output_db10 = db10;
                Some(id)
            }
            FxEdit::Toggle(id) => {
                let node = next.node_mut(id)?;
                node.enabled = !node.enabled;
                Some(id)
            }
            FxEdit::BranchLevel(parent, id, db10) => {
                next.branch_mut(parent, id)?.db10 = db10;
                Some(id)
            }
            FxEdit::BranchSolo(parent, id) => {
                let mix = next.branch_mut(parent, id)?;
                mix.solo = !mix.solo;
                Some(id)
            }
            FxEdit::SetParallel(id, parallel) => {
                let node = next.node_mut(id)?;
                match std::mem::replace(
                    &mut node.kind,
                    FxKind::SerialChain {
                        children: Vec::new(),
                    },
                ) {
                    FxKind::SerialChain { children }
                    | FxKind::ParallelChain { branches: children } => {
                        node.kind = if parallel {
                            FxKind::ParallelChain { branches: children }
                        } else {
                            FxKind::SerialChain { children }
                        };
                    }
                    other => {
                        node.kind = other;
                        return Err("Only containers support Serial / Parallel mode".into());
                    }
                }
                Some(id)
            }
            FxEdit::Parameter(id, parameter, value) => {
                if !value.is_finite() {
                    return Err("Parameter must be finite".into());
                }
                match &mut next.node_mut(id)?.kind {
                    FxKind::Crossover { hz, .. }
                        if parameter == 0 && (20.0..=20000.0).contains(&value) =>
                    {
                        *hz = value.round() as u16
                    }
                    FxKind::Effect { parameters, .. } => {
                        parameters.insert(parameter, value);
                    }
                    _ => return Err("Parameter out of range".into()),
                }
                Some(id)
            }
            FxEdit::Sidechain(id, source) => {
                let node = next.node_mut(id)?;
                if !matches!(node.kind, FxKind::Effect { .. }) {
                    return Err("Only effects support sidechain input".into());
                }
                node.sidechain = source;
                Some(id)
            }
        };
        let mut ids = std::collections::HashSet::new();
        validate(&next.nodes, 0, &mut ids)?;
        if next.nodes.is_empty() && !self.nodes.is_empty() {
            next.wiring = None;
        } else if let Some(w) = &mut next.wiring
            && !self
                .nodes
                .iter()
                .map(|n| n.id)
                .eq(next.nodes.iter().map(|n| n.id))
        {
            w.rebase(&self.nodes, &next.nodes)?;
        }
        next.revision = self.revision.wrapping_add(1);
        *self = next;
        Ok(selected)
    }
    fn branch_mut(&mut self, parent: FxId, id: FxId) -> Result<&mut BranchMix, String> {
        let FxKind::ParallelChain { branches } = &mut self.node_mut(parent)?.kind else {
            return Err("Select a parallel chain".into());
        };
        branches
            .iter_mut()
            .find(|n| n.id == id)
            .map(|n| &mut n.branch_mix)
            .ok_or_else(|| "Branch is no longer in this parallel chain".into())
    }
    fn node_mut(&mut self, id: FxId) -> Result<&mut FxNode, String> {
        self.nodes
            .iter_mut()
            .find_map(|node| node.find_mut(id))
            .ok_or_else(|| "Nonexistent FX".into())
    }
}
pub(super) fn validate(
    nodes: &[FxNode],
    depth: usize,
    ids: &mut std::collections::HashSet<FxId>,
) -> Result<(), String> {
    if depth > 32 {
        return Err("Maximum 32 FX levels".into());
    }
    if depth == 0 {
        super::bands::validate(nodes, 0, 24000)?;
    }
    for node in nodes {
        if let Some(data) = &node.dsp_patch
            && (data.len() > 4096
                || !matches!(&node.kind,super::FxKind::Effect { plugin_id:super::TrackDevice::Hay{catalog_id},..} if catalog_id=="hay.fx.compressor"))
        {
            return Err("Incompatible FX patch".into());
        }
        if !(FxNode::OUTPUT_MIN..=FxNode::OUTPUT_MAX).contains(&node.output_db10) {
            return Err("FX output trim out of range".into());
        }
        if !(BranchMix::MIN..=BranchMix::MAX).contains(&node.branch_mix.db10) {
            return Err("Branch level out of range".into());
        }
        if !ids.insert(node.id) {
            return Err("Duplicate FX identity".into());
        }
        if ids.len() > 256 {
            return Err("Maximum 256 FX nodes per track".into());
        }
        if let Some(children) = node.children() {
            validate(children, depth + 1, ids)?;
        }
    }
    Ok(())
}
fn take(nodes: &mut Vec<FxNode>, id: FxId) -> Option<FxNode> {
    if let Some(index) = nodes.iter().position(|node| node.id == id) {
        return Some(nodes.remove(index));
    }
    nodes
        .iter_mut()
        .find_map(|node| take(node.children_mut()?, id))
}
fn insert(nodes: &mut Vec<FxNode>, node: FxNode, place: FxPlacement) -> Result<(), String> {
    match place {
        FxPlacement::Inside(None) => nodes.push(node),
        FxPlacement::Inside(Some(id)) => {
            let parent = nodes
                .iter_mut()
                .find_map(|node| node.find_mut(id))
                .ok_or("Nonexistent container")?;
            parent
                .children_mut()
                .ok_or("An effect cannot contain children")?
                .push(node);
        }
        FxPlacement::Before(id) | FxPlacement::After(id) => {
            let siblings = siblings(nodes, id).ok_or("Nonexistent target")?;
            let index = siblings.iter().position(|node| node.id == id).unwrap();
            siblings.insert(
                index + usize::from(matches!(place, FxPlacement::After(_))),
                node,
            );
        }
    }
    Ok(())
}
fn siblings(nodes: &mut Vec<FxNode>, id: FxId) -> Option<&mut Vec<FxNode>> {
    if nodes.iter().any(|node| node.id == id) {
        return Some(nodes);
    }
    nodes
        .iter_mut()
        .find_map(|node| siblings(node.children_mut()?, id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::track::TrackDevice;
    use std::collections::BTreeMap;

    fn dummy_fx(name: &str) -> FxNode {
        FxNode::new(
            name,
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.utility".into(),
                },
                parameters: BTreeMap::new(),
            },
        )
    }

    #[test]
    fn set_parallel_toggles_container_preserving_children_and_ids() {
        let mut chain = FxChain::new();
        let container = FxNode::new(
            "Container",
            FxKind::SerialChain {
                children: Vec::new(),
            },
        );
        let container_id = container.id;
        chain
            .apply(FxEdit::Insert(container, FxPlacement::Inside(None)))
            .unwrap();
        let fx_a = dummy_fx("Filter");
        let fx_a_id = fx_a.id;
        let fx_b = dummy_fx("Reverb");
        let fx_b_id = fx_b.id;
        chain
            .apply(FxEdit::Insert(
                fx_a,
                FxPlacement::Inside(Some(container_id)),
            ))
            .unwrap();
        chain
            .apply(FxEdit::Insert(
                fx_b,
                FxPlacement::Inside(Some(container_id)),
            ))
            .unwrap();

        chain
            .apply(FxEdit::SetParallel(container_id, true))
            .unwrap();
        assert!(matches!(
            chain.find(container_id).unwrap().kind,
            FxKind::ParallelChain { .. }
        ));
        let children: Vec<_> = chain
            .find(container_id)
            .unwrap()
            .children()
            .unwrap()
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(children, vec![fx_a_id, fx_b_id]);

        // Direct children now accept level/solo adjustments in parallel mode.
        chain
            .apply(FxEdit::BranchLevel(container_id, fx_a_id, -60))
            .unwrap();
        assert_eq!(chain.find(fx_a_id).unwrap().branch_mix.db10, -60);

        // Switching back to Serial keeps children and their IDs intact.
        chain
            .apply(FxEdit::SetParallel(container_id, false))
            .unwrap();
        assert!(matches!(
            chain.find(container_id).unwrap().kind,
            FxKind::SerialChain { .. }
        ));
        let children: Vec<_> = chain
            .find(container_id)
            .unwrap()
            .children()
            .unwrap()
            .iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(children, vec![fx_a_id, fx_b_id]);

        // A leaf effect rejects SetParallel.
        assert!(chain.apply(FxEdit::SetParallel(fx_a_id, true)).is_err());
    }
}
