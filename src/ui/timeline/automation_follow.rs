//! Helpers to keep track automation synchronized with Arrangement clip edits.
use elevate::musical::{
    track::TrackId,
    track_automation::{ArrangementAutomation, AutomationLane, AutomationParam, AutomationPoint},
};
use std::collections::BTreeMap;

const RANGE_EPS: f64 = 1e-4;

#[derive(Clone, Debug)]
pub(in crate::ui) struct TrackAutomationSlice {
    pub track_id: TrackId,
    pub relative_start: f64,
    pub span_beats: f64,
    pub lanes: BTreeMap<AutomationParam, Vec<AutomationPoint>>,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::ui) struct ClipAutomationMove {
    pub src_track: TrackId,
    pub src_start: f64,
    pub src_end: f64,
    pub dest_track: TrackId,
    pub dest_start: f64,
}

pub(in crate::ui) fn copy_track_automation_range(
    automation: &ArrangementAutomation,
    track_id: TrackId,
    start_beat: f64,
    end_beat: f64,
) -> BTreeMap<AutomationParam, Vec<AutomationPoint>> {
    let mut out = BTreeMap::new();
    let Some(track) = automation.track(track_id) else {
        return out;
    };
    if !start_beat.is_finite() || !end_beat.is_finite() || end_beat <= start_beat {
        return out;
    }
    track.for_each_non_empty(|param, lane| {
        let rel: Vec<AutomationPoint> = lane
            .points()
            .iter()
            .filter(|pt| pt.beat >= start_beat - RANGE_EPS && pt.beat <= end_beat + RANGE_EPS)
            .map(|pt| {
                AutomationPoint::with_curve((pt.beat - start_beat).max(0.0), pt.value, pt.curve)
            })
            .collect();
        if !rel.is_empty() {
            out.insert(param, rel);
        }
    });
    out
}

pub(in crate::ui) fn delete_track_automation_range(
    automation: &mut ArrangementAutomation,
    track_id: TrackId,
    start_beat: f64,
    end_beat: f64,
) {
    if !start_beat.is_finite() || !end_beat.is_finite() || end_beat <= start_beat {
        return;
    }
    let Some(track) = automation.tracks.get_mut(&track_id) else {
        return;
    };
    let mut params = vec![AutomationParam::Volume, AutomationParam::Pan];
    params.extend(track.extra.keys().copied());
    for param in params {
        let lane = track.lane_mut(param);
        let kept: Vec<AutomationPoint> = lane
            .points()
            .iter()
            .copied()
            .filter(|pt| pt.beat < start_beat - RANGE_EPS || pt.beat > end_beat + RANGE_EPS)
            .collect();
        if kept.len() != lane.len()
            && let Ok(rebuilt) = AutomationLane::restore(kept)
        {
            *lane = rebuilt;
        }
    }
    automation.cleanup_empty();
}

pub(in crate::ui) fn paste_track_automation_range(
    automation: &mut ArrangementAutomation,
    track_id: TrackId,
    dest_start: f64,
    span_beats: f64,
    lanes: &BTreeMap<AutomationParam, Vec<AutomationPoint>>,
) {
    if lanes.is_empty() || !dest_start.is_finite() || !span_beats.is_finite() || span_beats <= 0.0 {
        return;
    }
    let dest_start = dest_start.max(0.0);
    let dest_end = dest_start + span_beats;
    for (&param, rel_points) in lanes {
        let lane = automation.lane_mut(track_id, param);
        let mut next: Vec<AutomationPoint> = lane
            .points()
            .iter()
            .copied()
            .filter(|pt| pt.beat < dest_start - RANGE_EPS || pt.beat > dest_end + RANGE_EPS)
            .collect();
        for pt in rel_points {
            next.push(AutomationPoint::with_curve(
                (dest_start + pt.beat).max(0.0),
                pt.value,
                pt.curve,
            ));
        }
        if let Ok(rebuilt) = AutomationLane::restore(next) {
            *lane = rebuilt;
        }
    }
}

pub(in crate::ui) fn relocate_clips_automation(
    automation: &mut ArrangementAutomation,
    moves: &[ClipAutomationMove],
) {
    if moves.is_empty() {
        return;
    }
    let snapshots: Vec<_> = moves
        .iter()
        .map(|m| {
            (
                *m,
                copy_track_automation_range(automation, m.src_track, m.src_start, m.src_end),
            )
        })
        .collect();
    for (m, lanes) in &snapshots {
        if !lanes.is_empty() {
            delete_track_automation_range(automation, m.src_track, m.src_start, m.src_end);
        }
    }
    for (m, lanes) in &snapshots {
        if !lanes.is_empty() {
            let span = (m.src_end - m.src_start).max(0.0);
            paste_track_automation_range(automation, m.dest_track, m.dest_start, span, lanes);
        }
    }
}
