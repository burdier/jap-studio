//! Ediciones estructurales de pistas. Un nivel de grupos, orden estable e IDs no reutilizados.
use super::{HiloMode, Track, TrackId, TrackKind, validate_track_structure};

#[derive(Clone, Copy)]
pub enum TrackEdit {
    Insert,
    InsertReturn,
    Delete,
    Duplicate,
    Group,
    Tejer,
    Ungroup,
    Move { target: TrackId, after: bool },
}

pub fn edit_tracks(
    tracks: &[Track],
    selected: &[TrackId],
    edit: TrackEdit,
    cursor: usize,
) -> Result<(Vec<Track>, Vec<Option<usize>>), String> {
    let selected: Vec<_> = tracks
        .iter()
        .filter(|t| {
            selected.contains(&t.id) || t.parent.is_some_and(|parent| selected.contains(&parent))
        })
        .map(|t| t.id)
        .collect();
    let mut output = tracks.to_vec();
    let mut duplicates = Vec::new();
    match edit {
        TrackEdit::Insert => {
            let track = Track::new("Nueva pista", TrackKind::Audio);
            let mut at = (cursor + 1).min(output.len());
            if let Some(current) = tracks.get(cursor) {
                let block_group = (current.kind == TrackKind::Group && current.hilo.is_none())
                    .then_some(current.id)
                    .or_else(|| {
                        current.parent.filter(|parent| {
                            tracks
                                .iter()
                                .any(|group| group.id == *parent && group.hilo.is_none())
                        })
                    });
                if let Some(group_id) = block_group {
                    while at < output.len() && output[at].parent == Some(group_id) {
                        at += 1;
                    }
                }
            }
            output.insert(at, track);
        }
        TrackEdit::InsertReturn => {
            let existing = tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Effect)
                .count();
            let letter = (b'A' + (existing % 26) as u8) as char;
            let name = if existing < 26 {
                format!("Return {letter}")
            } else {
                format!("Return {}", existing + 1)
            };
            let track = Track::new(name, TrackKind::Effect);
            output.push(track);
        }
        TrackEdit::Delete => {
            output.retain(|t| !selected.contains(&t.id));
            for track in &mut output {
                track.sends.retain(|s| !selected.contains(&s.target));
            }
            remap_removed_weave_steps(tracks, &mut output)?;
        }
        TrackEdit::Duplicate => {
            let mut copies = Vec::new();
            let mut groups = Vec::new();
            for original in tracks.iter().filter(|t| selected.contains(&t.id)) {
                let mut copy = original.clone();
                copy.id = Track::new("", original.kind).id;
                duplicates.push((copy.id, original.id));
                copy.name = format!("{} copia", original.name).into();
                // La única instancia de instrumento sigue asignada a su pista original.
                copy.instrument = None;
                if copy.kind == TrackKind::Group {
                    copy.hilo = None;
                }
                copy.chain = original.chain.duplicate();
                if copy.kind == TrackKind::Group {
                    groups.push((original.id, copy.id));
                }
                copy.parent = copy.parent.map(|id| {
                    groups
                        .iter()
                        .find(|(old, _)| *old == id)
                        .map_or(id, |(_, new)| *new)
                });
                copies.push(copy);
            }
            let position = tracks
                .iter()
                .rposition(|t| selected.contains(&t.id))
                .map_or(output.len(), |i| i + 1);
            output.splice(position..position, copies);
        }
        TrackEdit::Group => {
            let members: Vec<_> = tracks
                .iter()
                .filter(|t| {
                    selected.contains(&t.id) && t.kind != TrackKind::Group && t.accepts_clips()
                })
                .cloned()
                .collect();
            if members.len() < 2 {
                return Err("Selecciona al menos dos pistas con Ctrl+clic o Shift+clic".into());
            }
            let position = tracks
                .iter()
                .position(|t| selected.contains(&t.id))
                .unwrap_or(0);
            let group = Track::new("Grupo", TrackKind::Group);
            let id = group.id;
            output.retain(|t| !selected.contains(&t.id));
            let position = position.min(output.len());
            output.splice(
                position..position,
                std::iter::once(group).chain(members.into_iter().map(|mut t| {
                    t.parent = Some(id);
                    t
                })),
            );
        }
        TrackEdit::Tejer => {
            let member_ids: Vec<_> = tracks
                .iter()
                .filter(|t| {
                    selected.contains(&t.id) && t.kind != TrackKind::Group && t.accepts_clips()
                })
                .map(|t| t.id)
                .collect();
            if member_ids.len() < 2 {
                return Err("Selecciona al menos dos pistas con Ctrl+clic o Shift+clic".into());
            }
            let mut group = Track::new("Tejer", TrackKind::Group);
            group.hilo = Some(HiloMode::RoundRobin);
            let id = group.id;
            for t in &mut output {
                if member_ids.contains(&t.id) {
                    t.parent = Some(id);
                }
            }
            let position = output
                .iter()
                .position(|t| t.kind == TrackKind::Effect)
                .unwrap_or(output.len());
            output.insert(position, group);
        }
        TrackEdit::Ungroup => {
            let groups: Vec<_> = tracks
                .iter()
                .filter(|t| selected.contains(&t.id))
                .filter_map(|t| {
                    if t.kind == TrackKind::Group {
                        Some(t.id)
                    } else {
                        t.parent
                    }
                })
                .collect();
            output.retain(|t| !groups.contains(&t.id));
            for t in &mut output {
                if t.parent.is_some_and(|id| groups.contains(&id)) {
                    t.parent = None;
                }
            }
        }
        TrackEdit::Move { target, after } => {
            let source = tracks
                .get(cursor)
                .ok_or("La pista que se quiere mover ya no existe")?;
            let destination = tracks
                .iter()
                .find(|track| track.id == target)
                .ok_or("La pista de destino ya no existe")?;
            let folder_parent = |track: &Track| {
                track.parent.filter(|parent| {
                    tracks
                        .iter()
                        .any(|group| group.id == *parent && group.hilo.is_none())
                })
            };
            if folder_parent(source) != folder_parent(destination) {
                return Err("Mueve pistas dentro del mismo grupo o nivel".into());
            }
            if source.id != target {
                let source_index = output
                    .iter()
                    .position(|track| track.id == source.id)
                    .expect("pista de origen presente");
                let moved = output.remove(source_index);
                let destination_index = output
                    .iter()
                    .position(|track| track.id == target)
                    .expect("pista de destino presente");
                output.insert(destination_index + usize::from(after), moved);
            }
        }
    }
    // Mantener contiguos los hijos de grupos carpeta; las ramas de Tejer/Hilo conservan su posición.
    let folder_child = |track: &Track| {
        track.parent.is_some_and(|parent| {
            output
                .iter()
                .any(|group| group.id == parent && group.hilo.is_none())
        })
    };
    let mut ordered = Vec::with_capacity(output.len());
    for track in &output {
        if folder_child(track) {
            continue;
        }
        ordered.push(track.clone());
        if track.kind == TrackKind::Group && track.hilo.is_none() {
            ordered.extend(
                output
                    .iter()
                    .filter(|child| child.parent == Some(track.id))
                    .cloned(),
            );
        }
    }
    let sources = ordered
        .iter()
        .map(|t| {
            let id = duplicates
                .iter()
                .find(|(new, _)| *new == t.id)
                .map_or(t.id, |(_, old)| *old);
            tracks.iter().position(|old| old.id == id)
        })
        .collect();
    validate_track_structure(&ordered)?;
    Ok((ordered, sources))
}

/// Una secuencia local sigue a la identidad de la rama al borrar una hija.
fn remap_removed_weave_steps(before: &[Track], after: &mut [Track]) -> Result<(), String> {
    for index in 0..after.len() {
        let group = &after[index];
        let Some(rule) = group.weave_rule.as_ref() else {
            continue;
        };
        let instrument_branches = |tracks: &[Track]| {
            tracks
                .iter()
                .filter(|branch| branch.parent == Some(group.id) && branch.instrument.is_some())
                .map(|branch| branch.id)
                .collect::<Vec<_>>()
        };
        let original = instrument_branches(before);
        let surviving = instrument_branches(after);
        if surviving.len() == original.len() {
            continue;
        }
        let steps = rule
            .steps()
            .iter()
            .filter_map(|&step| {
                let id = original.get(usize::from(step))?;
                surviving
                    .iter()
                    .position(|branch| branch == id)
                    .map(|position| position as u8)
            })
            .collect::<Vec<_>>();
        after[index].weave_rule = if steps.is_empty() {
            None
        } else {
            Some(super::super::weave::WeaveRule::new(steps)?)
        };
    }
    Ok(())
}
