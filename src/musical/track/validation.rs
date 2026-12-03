//! Single hierarchy rule for the UI, batches, and the Loro document.
use super::{Track, TrackId, TrackKind};
use std::collections::HashMap;

pub fn validate_track_structure(tracks: &[Track]) -> Result<(), String> {
    if tracks
        .iter()
        .any(|track| track.hilo.is_some() && track.kind != TrackKind::Group)
    {
        return Err("Only a group can be a Thread".into());
    }
    if tracks
        .iter()
        .any(|track| track.kind == TrackKind::Group && track.instrument.is_some())
    {
        return Err("Thread instruments belong to its child tracks".into());
    }
    validate_track_layout_with_hilos(
        tracks
            .iter()
            .map(|track| (track.id, track.kind, track.parent, track.hilo.is_some())),
    )?;
    for group in tracks.iter().filter(|track| track.hilo.is_some()) {
        let plan = super::super::hilo::HiloPlan::compile(tracks, group.id, group.hilo.unwrap())?;
        if group
            .weave_rule
            .as_ref()
            .is_some_and(|rule| !rule.valid_for(plan.instruments().count()))
        {
            return Err("Weave: rule references a nonexistent branch".into());
        }
    }
    if tracks
        .iter()
        .any(|track| track.weave_rule.is_some() && track.hilo.is_none())
    {
        return Err("A Weave rule requires an active Thread".into());
    }
    Ok(())
}

/// Order is the visible order: folder groups followed by their children; a Thread allows distributed branches.
pub fn validate_track_layout(
    tracks: impl IntoIterator<Item = (TrackId, TrackKind, Option<TrackId>)>,
) -> Result<(), String> {
    validate_track_layout_with_hilos(
        tracks
            .into_iter()
            .map(|(id, kind, parent)| (id, kind, parent, false)),
    )
}

/// Validates hierarchy allowing a Thread (Weave) group to link tracks without moving or making them contiguous.
pub fn validate_track_layout_with_hilos(
    tracks: impl IntoIterator<Item = (TrackId, TrackKind, Option<TrackId>, bool)>,
) -> Result<(), String> {
    let tracks: Vec<_> = tracks.into_iter().collect();
    let mut ids = HashMap::with_capacity(tracks.len());
    for (index, (id, _, _, _)) in tracks.iter().enumerate() {
        if ids.insert(*id, index).is_some() {
            return Err("Duplicate track ID".into());
        }
    }
    let mut active_group = None;
    for (id, kind, parent, is_hilo) in &tracks {
        match parent {
            None => active_group = (*kind == TrackKind::Group && !*is_hilo).then_some(*id),
            Some(parent) => {
                let Some(&index) = ids.get(parent) else {
                    return Err("Track group is missing".into());
                };
                let (_, parent_kind, grandparent, parent_is_hilo) = tracks[index];
                if parent_kind != TrackKind::Group {
                    return Err("Track parent is not a group".into());
                }
                if grandparent.is_some() || *kind == TrackKind::Group {
                    return Err("Only one level of groups is supported".into());
                }
                if !parent_is_hilo && active_group != Some(*parent) {
                    return Err("Children must follow their group contiguously".into());
                }
            }
        }
    }
    Ok(())
}
