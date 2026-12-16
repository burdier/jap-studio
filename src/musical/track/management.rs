//! Structural track edits. Single group nesting level, stable ordering, and non-reused IDs.
use super::{HiloMode, Track, TrackId, TrackKind, validate_track_structure};

#[derive(Clone, Copy)]
pub enum TrackEdit {
    Insert,
    InsertReturn,
    Delete,
    Duplicate,
    Group,
    Tejer,
    DisableThread,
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
            let track = Track::new("New Track", TrackKind::Audio);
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
                copy.name = format!("{} copy", original.name).into();
                // The single instrument instance remains assigned to its original track.
                copy.instrument = None;
                copy.midi_enabled = false;
                if copy.kind == TrackKind::Group {
                    copy.hilo = None;
                    copy.weave_rule = None;
                }
                if copy.is_return() {
                    copy.sends.clear();
                }
                copy.chain = original.chain.duplicate();
                if copy.kind == TrackKind::Group {
                    groups.push((original.id, copy.id));
                }
                copy.parent = copy.parent.and_then(|id| {
                    if let Some((_, new)) = groups.iter().find(|(old, _)| *old == id) {
                        Some(*new)
                    } else if tracks
                        .iter()
                        .any(|group| group.id == id && group.hilo.is_some())
                    {
                        // A duplicated track starts unlinked from an existing Thread bus.
                        None
                    } else {
                        Some(id)
                    }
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
                return Err("Select at least two tracks with Ctrl+click or Shift+click".into());
            }
            let position = tracks
                .iter()
                .position(|t| selected.contains(&t.id))
                .unwrap_or(0);
            let group = Track::new("Group", TrackKind::Group);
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
                return Err("Select at least two tracks with Ctrl+click or Shift+click".into());
            }
            let mut group = Track::new("Thread", TrackKind::Group);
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
        TrackEdit::DisableThread => {
            // Ordinary folders require contiguous children. The common ordering
            // pass below restores that layout and maps all clips by track ID.
            let bus = output
                .get_mut(cursor)
                .filter(|t| t.hilo.is_some())
                .ok_or("Select an active Thread")?;
            bus.hilo = None;
            bus.weave_rule = None;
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
            let source = tracks.get(cursor).ok_or("Track to move no longer exists")?;
            let destination = tracks
                .iter()
                .find(|track| track.id == target)
                .ok_or("Target track no longer exists")?;
            let folder_parent = |track: &Track| {
                track.parent.filter(|parent| {
                    tracks
                        .iter()
                        .any(|group| group.id == *parent && group.hilo.is_none())
                })
            };
            if folder_parent(source) != folder_parent(destination) {
                return Err("Move tracks within the same group or level".into());
            }
            if source.id != target {
                let source_index = output
                    .iter()
                    .position(|track| track.id == source.id)
                    .expect("source track present");
                let moved = output.remove(source_index);
                let destination_index = output
                    .iter()
                    .position(|track| track.id == target)
                    .expect("target track present");
                output.insert(destination_index + usize::from(after), moved);
            }
        }
    }
    // Keep folder group children contiguous; Weave/Thread branches preserve their position.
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

/// Keep sequence steps tied to instruments when membership changes.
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
        if surviving == original {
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

/// The FX rack names individual instruments, never whole folders. Existing
/// buses keep their clips, audio children, FX and stable routing identity.
pub fn set_thread_members(
    tracks: &[Track],
    group: Option<TrackId>,
    selected: &[TrackId],
    mode: HiloMode,
) -> Result<(Vec<Track>, Vec<Option<usize>>, TrackId), String> {
    for id in selected {
        let track = tracks
            .iter()
            .find(|t| t.id == *id)
            .ok_or("Track no longer exists")?;
        if track.instrument.is_none()
            || track.is_return()
            || (track.parent.is_some() && track.parent != group)
        {
            return Err("Choose ungrouped instrument tracks".into());
        }
    }
    let Some(group) = group else {
        let (mut output, sources) = edit_tracks(tracks, selected, TrackEdit::Tejer, 0)?;
        let index = sources
            .iter()
            .position(Option::is_none)
            .ok_or("Missing Thread bus")?;
        output[index].hilo = Some(mode);
        let id = output[index].id;
        return Ok((output, sources, id));
    };
    let mut output = tracks.to_vec();
    let bus = output
        .iter_mut()
        .find(|t| t.id == group && t.kind == TrackKind::Group)
        .ok_or("Select an existing group")?;
    bus.hilo = Some(mode);
    for track in &mut output {
        if selected.contains(&track.id) {
            track.parent = Some(group);
        } else if track.parent == Some(group) && track.instrument.is_some() {
            track.parent = None;
        }
    }
    remap_removed_weave_steps(tracks, &mut output)?;
    validate_track_structure(&output)?;
    Ok((output, (0..tracks.len()).map(Some).collect(), group))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::musical::{
        fx::{FxChain, FxEdit, FxId, FxKind, FxNode, FxPlacement},
        model::InstrumentId,
        track::TrackDevice,
        weave::WeaveRule,
    };
    use std::collections::{BTreeMap, HashSet};

    fn collect_ids(nodes: &[FxNode], out: &mut HashSet<FxId>) {
        for node in nodes {
            assert!(out.insert(node.id), "duplicate FxId inside chain");
            if let Some(children) = node.children() {
                collect_ids(children, out);
            }
        }
    }

    #[test]
    fn duplicating_thread_clears_hilo_weave_rule_and_midi_enabled_with_unique_ids() {
        let mut group = Track::new("Thread", TrackKind::Group);
        group.hilo = Some(HiloMode::RoundRobin);
        group.weave_rule = Some(WeaveRule::new(vec![0, 1]).unwrap());

        let mut child_a = Track::new("Synth A", TrackKind::Synth);
        child_a.parent = Some(group.id);
        child_a.instrument = Some(InstrumentId::fresh());
        child_a.midi_enabled = true;
        let leaf = FxNode::new(
            "Filter",
            FxKind::Effect {
                plugin_id: TrackDevice::Hay {
                    catalog_id: "hay.filter".into(),
                },
                parameters: BTreeMap::from([(0, 800.0)]),
            },
        );
        let container = FxNode::new(
            "Rack",
            FxKind::SerialChain {
                children: vec![leaf],
            },
        );
        let mut chain = FxChain::new();
        chain
            .apply(FxEdit::Insert(container, FxPlacement::Inside(None)))
            .unwrap();
        child_a.chain = chain;

        let mut child_b = Track::new("Synth B", TrackKind::Synth);
        child_b.parent = Some(group.id);
        child_b.instrument = Some(InstrumentId::fresh());

        let tracks = vec![group.clone(), child_a.clone(), child_b.clone()];
        let (dup_all, _) = edit_tracks(&tracks, &[group.id], TrackEdit::Duplicate, 0).unwrap();
        assert_eq!(dup_all.len(), 6);
        let unique_track_ids: HashSet<TrackId> = dup_all.iter().map(|t| t.id).collect();
        assert_eq!(unique_track_ids.len(), 6);

        let dup_group = dup_all
            .iter()
            .find(|t| t.id != group.id && t.kind == TrackKind::Group)
            .expect("duplicated group");
        assert_eq!(dup_group.hilo, None);
        assert_eq!(dup_group.weave_rule, None);

        let dup_a = dup_all
            .iter()
            .find(|t| t.parent == Some(dup_group.id) && t.name.as_ref() == "Synth A copy")
            .expect("duplicated child A");
        assert!(!dup_a.midi_enabled);
        assert_eq!(dup_a.instrument, None);

        let mut orig_fx = HashSet::new();
        let mut dup_fx = HashSet::new();
        collect_ids(child_a.chain.nodes(), &mut orig_fx);
        collect_ids(dup_a.chain.nodes(), &mut dup_fx);
        assert_eq!(orig_fx.len(), 2);
        assert_eq!(dup_fx.len(), 2);
        assert!(orig_fx.is_disjoint(&dup_fx));

        // Duplicating a single branch of an active Thread detaches the copy from that Thread.
        let (dup_branch, _) = edit_tracks(&tracks, &[child_a.id], TrackEdit::Duplicate, 1).unwrap();
        assert_eq!(dup_branch.len(), 4);
        let copied_branch = dup_branch
            .iter()
            .find(|t| !tracks.iter().any(|old| old.id == t.id))
            .expect("copied branch");
        assert_eq!(copied_branch.parent, None);
        assert!(!copied_branch.midi_enabled);
    }
}
