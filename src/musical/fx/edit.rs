//! Ediciones transaccionales: rechazan ciclos y destinos obsoletos sin perder nodos.
use super::{BranchMix, FxChain, FxId, FxKind, FxNode};

#[derive(Clone, Copy, Debug)]
pub enum FxPlacement {
    Inside(Option<FxId>),
    Before(FxId),
    After(FxId),
}
#[derive(Clone, Debug)]
pub enum FxEdit {
    Insert(FxNode, FxPlacement),
    Remove(FxId),
    Duplicate(FxId),
    Rename(FxId, String),
    Toggle(FxId),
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
            FxEdit::Insert(node, place) => {
                let id = node.id;
                insert(&mut next.nodes, node, place)?;
                Some(id)
            }
            FxEdit::Remove(id) => {
                take(&mut next.nodes, id).ok_or("FX inexistente")?;
                None
            }
            FxEdit::Duplicate(id) => {
                let mut node = next.find(id).ok_or("FX inexistente")?.duplicate();
                node.name.push_str(" copia");
                let new_id = node.id;
                insert(&mut next.nodes, node, FxPlacement::After(id))?;
                Some(new_id)
            }
            FxEdit::Move(id, place) => {
                let target = match place {
                    FxPlacement::Inside(id) => id,
                    FxPlacement::Before(id) | FxPlacement::After(id) => Some(id),
                };
                let node = next.find(id).ok_or("FX inexistente")?;
                if target.is_some_and(|target| node.find(target).is_some()) {
                    return Err(
                        "No puedes mover un contenedor dentro de sí mismo o de sus hijos".into(),
                    );
                }
                let node = take(&mut next.nodes, id).ok_or("FX inexistente")?;
                insert(&mut next.nodes, node, place)?;
                Some(id)
            }
            FxEdit::Rename(id, name) => {
                let name = name.trim();
                if name.is_empty() || name.contains(['\n', '\r', '\0']) {
                    return Err("Escribe un nombre de una sola línea".into());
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
                    return Err("Selecciona Hey Convolver".into());
                };
                if catalog_id != super::cabinet::ID
                    || (model as usize) >= super::cabinet::MODELS.len()
                {
                    return Err("Preset de convolver inválido".into());
                }
                node.cabinet_ir = ir;
                parameters.insert(0, model as f32);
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
                        return Err("Solo los contenedores admiten modo Serie / Paralelo".into());
                    }
                }
                Some(id)
            }
            FxEdit::Parameter(id, parameter, value) => {
                if !value.is_finite() {
                    return Err("El parámetro debe ser finito".into());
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
                    _ => return Err("Parámetro fuera de rango".into()),
                }
                Some(id)
            }
            FxEdit::Sidechain(id, source) => {
                let node = next.node_mut(id)?;
                if !matches!(node.kind, FxKind::Effect { .. }) {
                    return Err("Solo los efectos admiten entrada de sidechain".into());
                }
                node.sidechain = source;
                Some(id)
            }
        };
        let mut ids = std::collections::HashSet::new();
        validate(&next.nodes, 0, &mut ids)?;
        next.revision = self.revision.wrapping_add(1);
        *self = next;
        Ok(selected)
    }
    fn branch_mut(&mut self, parent: FxId, id: FxId) -> Result<&mut BranchMix, String> {
        let FxKind::ParallelChain { branches } = &mut self.node_mut(parent)?.kind else {
            return Err("Selecciona un paralelo".into());
        };
        branches
            .iter_mut()
            .find(|n| n.id == id)
            .map(|n| &mut n.branch_mix)
            .ok_or_else(|| "La rama ya no está en este paralelo".into())
    }
    fn node_mut(&mut self, id: FxId) -> Result<&mut FxNode, String> {
        self.nodes
            .iter_mut()
            .find_map(|node| node.find_mut(id))
            .ok_or_else(|| "FX inexistente".into())
    }
}
pub(super) fn validate(
    nodes: &[FxNode],
    depth: usize,
    ids: &mut std::collections::HashSet<FxId>,
) -> Result<(), String> {
    if depth > 32 {
        return Err("Máximo 32 niveles de FX".into());
    }
    if depth == 0 {
        super::bands::validate(nodes, 0, 24000)?;
    }
    for node in nodes {
        if !(BranchMix::MIN..=BranchMix::MAX).contains(&node.branch_mix.db10) {
            return Err("Nivel de rama fuera de rango".into());
        }
        if !ids.insert(node.id) {
            return Err("Identidad FX duplicada".into());
        }
        if ids.len() > 256 {
            return Err("Máximo 256 nodos FX por pista".into());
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
                .ok_or("Contenedor inexistente")?;
            parent
                .children_mut()
                .ok_or("Un efecto no admite hijos")?
                .push(node);
        }
        FxPlacement::Before(id) | FxPlacement::After(id) => {
            let siblings = siblings(nodes, id).ok_or("Destino inexistente")?;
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
            "Contenedor",
            FxKind::SerialChain {
                children: Vec::new(),
            },
        );
        let container_id = container.id;
        chain
            .apply(FxEdit::Insert(container, FxPlacement::Inside(None)))
            .unwrap();
        let fx_a = dummy_fx("Filtro");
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

        // Ahora los hijos directos admiten ajuste de nivel/solo en modo paralelo.
        chain
            .apply(FxEdit::BranchLevel(container_id, fx_a_id, -60))
            .unwrap();
        assert_eq!(chain.find(fx_a_id).unwrap().branch_mix.db10, -60);

        // Volver a Serie conserva los hijos y sus IDs intactos.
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

        // Un efecto hoja rechaza SetParallel.
        assert!(chain.apply(FxEdit::SetParallel(fx_a_id, true)).is_err());
    }
}
