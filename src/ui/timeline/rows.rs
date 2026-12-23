//! Coordinates shared by picking, hover, dragging, and trimming.
use super::Timeline;
use crate::ui::track_layout::TrackRow;

impl Timeline {
    pub(in crate::ui) fn holds_clip_layout(&self) -> bool {
        self.clip_drag.is_some()
            || self.trim_drag.is_some()
            || self.slip_drag.is_some()
            || self.midi_box.is_some()
    }

    fn pointer_slot(row: TrackRow, y: f32) -> usize {
        (((y - row.top) / (row.height / row.lanes as f32)) as usize).min(row.lanes - 1)
    }

    pub(super) fn in_band_lane(row: TrackRow, y: f32) -> bool {
        Self::pointer_slot(row, y) >= row.clip_lanes()
    }

    pub(super) fn lane_top(row: TrackRow, y: f32) -> f32 {
        row.top + Self::pointer_slot(row, y) as f32 * (row.height / row.lanes as f32)
    }

    pub(super) fn hits_layer(
        &self,
        row: TrackRow,
        y: f32,
        id: elevate::musical::clip::ClipId,
    ) -> bool {
        self.layout.as_ref().is_none_or(|layout| {
            let slot = Self::pointer_slot(row, y);
            // On Weave EQ band rows (Z1, Z2…), the parent clip controls the timing of
            // all bands: allow clicking and dragging the clip directly from there.
            slot >= row.clip_lanes() || layout.clip_slot(row, id) == slot
        })
    }

    pub(in crate::ui) fn preset_track_at(
        &self,
        position: gpui::Point<gpui::Pixels>,
        height: f32,
    ) -> Option<usize> {
        let bounds = self.bounds(super::TimelineArea::Lanes).get();
        self.row_at_y(f32::from(position.y - bounds.top()), height)
            .map(|row| row.track)
    }

    pub(super) fn row_at_y(&self, y: f32, default_height: f32) -> Option<TrackRow> {
        if let Some(layout) = &self.layout {
            return layout.at_y(y);
        }
        if y < 0.0 || default_height <= 0.0 {
            return None;
        }
        let track = (y / default_height).floor() as usize;
        Some(TrackRow {
            track,
            lanes: 1,
            bands: 0,
            selected_band: None,
            top: track as f32 * default_height,
            height: default_height,
        })
    }

    pub(super) fn drag_track_at_y(
        &self,
        y: f32,
        default_height: f32,
        count: usize,
    ) -> Option<usize> {
        if let Some(layout) = &self.layout {
            let y = y.clamp(0.0, (layout.height - 0.01).max(0.0));
            return layout.at_y(y).map(|r| r.track);
        }
        self.row_at_y(y.max(0.0), default_height)
            .map(|r| r.track.min(count.saturating_sub(1)))
    }
}
