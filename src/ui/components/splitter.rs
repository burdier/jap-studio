//! Reusable splitters with knurled hardware grip ribs between docked modules.
use crate::ui::{DesignSystem, components::button::etched_grain};
use gpui::{CursorStyle, Div, div, prelude::*, px, rgb, rgba};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(in crate::ui) enum SplitDrag {
    Tejer {
        start_x: f32,
        start_width: f32,
        max_width: f32,
    },
    Explorer {
        start_x: f32,
        start_width: f32,
    },
    TrackHeaders {
        start_x: f32,
        start_width: f32,
    },
    DrumWorkspace {
        start_x: f32,
        start_ratio: f32,
    },
    WorkspaceVertical {
        start_y: f32,
        start_ratio: f32,
    },
    TransportHeight {
        start_y: f32,
        start_height: f32,
    },
    TrackHeight {
        track_id: elevate::musical::track::TrackId,
        start_y: f32,
        start_height: f32,
    },
    TrackScrollY {
        start_y: f32,
        start_scroll: f32,
        max_scroll: f32,
        travel_px: f32,
    },
    FxScrollY {
        start_y: f32,
        start_scroll: f32,
        max_scroll: f32,
        travel_px: f32,
    },
    FxScrollX {
        start_x: f32,
        start_scroll: f32,
        max_scroll: f32,
        travel_px: f32,
    },
    ArrangementOverview {
        start_x: f32,
        start_y: f32,
        start_first_beat: f64,
        start_ppb: f64,
        total_beats: f64,
        rail_width: f32,
    },
}

/// Vertical divider (left ↔ right) between floating modules with an indicator pill.
pub(in crate::ui) fn vertical_splitter(ds: &DesignSystem, active: bool) -> Div {
    let track_line = if active {
        ds.accent
    } else {
        ds.module_border()
    };
    let dark = ds.is_dark();
    let rib_bg = if dark { 0xffffff32 } else { 0x0f172a36 };
    let grip_col = if active {
        rgba((ds.accent << 8) | 0xd8)
    } else {
        rgba(rib_bg)
    };
    div()
        .relative()
        .w(px(7.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ds.gutter_color()))
        .cursor(CursorStyle::ResizeLeftRight)
        .child(etched_grain(ds))
        .child(
            div()
                .w(px(1.0))
                .h_full()
                .bg(rgb(track_line))
                .opacity(if active { 0.85 } else { 0.45 }),
        )
        .child(
            div().absolute().flex().flex_col().gap(px(3.0)).children(
                (0..4).map(|_| div().w(px(3.0)).h(px(3.0)).rounded(px(0.5)).bg(grip_col)),
            ),
        )
}

/// Compact horizontal divider (top ↕ bottom) with knurled hardware grip ribs.
pub(in crate::ui) fn horizontal_splitter(ds: &DesignSystem, active: bool) -> Div {
    let track_line = if active {
        ds.accent
    } else {
        ds.module_border()
    };
    let dark = ds.is_dark();
    let rib_bg = if dark { 0xffffff32 } else { 0x0f172a36 };
    let grip_col = if active {
        rgba((ds.accent << 8) | 0xd8)
    } else {
        rgba(rib_bg)
    };
    div()
        .relative()
        .h(px(7.0))
        .w_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgb(ds.gutter_color()))
        .cursor(CursorStyle::ResizeUpDown)
        .child(etched_grain(ds))
        .child(
            div()
                .h(px(1.0))
                .w_full()
                .bg(rgb(track_line))
                .opacity(if active { 0.85 } else { 0.45 }),
        )
        .child(
            div()
                .absolute()
                .flex()
                .items_center()
                .gap(px(3.0))
                .children(
                    (0..5).map(|_| div().w(px(3.0)).h(px(3.0)).rounded(px(0.5)).bg(grip_col)),
                ),
        )
}
