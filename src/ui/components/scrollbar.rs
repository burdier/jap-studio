//! Reusable Ableton-style recessed vertical and horizontal scrollbars for workspace surfaces.
use crate::ui::DesignSystem;
use gpui::{CursorStyle, ElementId, Stateful, div, prelude::*, px, rgb, rgba};

pub(in crate::ui) const SCROLLBAR_THICKNESS: f32 = 12.0;
pub(in crate::ui) const MIN_THUMB_PX: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::ui) struct ScrollbarMetrics {
    pub track_px: f32,
    pub thumb_offset_px: f32,
    pub thumb_len_px: f32,
    pub scrollable: bool,
}

impl ScrollbarMetrics {
    pub fn compute(
        track_px: f32,
        viewport_px: f32,
        max_scroll_px: f32,
        scroll_pos_px: f32,
    ) -> Self {
        let track_px = track_px.max(0.0);
        let max_scroll_px = max_scroll_px.max(0.0);
        if max_scroll_px <= 0.5 || track_px <= 1.0 {
            return Self {
                track_px,
                thumb_offset_px: 0.0,
                thumb_len_px: track_px,
                scrollable: false,
            };
        }
        let viewport_px = viewport_px.max(1.0);
        let total = viewport_px + max_scroll_px;
        let frac = (viewport_px / total).clamp(0.06, 1.0);
        let min_thumb = MIN_THUMB_PX.min(track_px * 0.5).max(12.0_f32.min(track_px));
        let thumb_len_px = (track_px * frac).clamp(min_thumb, track_px);
        let travel = (track_px - thumb_len_px).max(0.0);
        let progress = (scroll_pos_px / max_scroll_px).clamp(0.0, 1.0);
        Self {
            track_px,
            thumb_offset_px: travel * progress,
            thumb_len_px,
            scrollable: true,
        }
    }

    pub fn travel_px(self) -> f32 {
        (self.track_px - self.thumb_len_px).max(1.0)
    }

    pub fn hit_thumb(self, local_px: f32) -> bool {
        local_px >= self.thumb_offset_px && local_px <= self.thumb_offset_px + self.thumb_len_px
    }

    pub fn scroll_for_drag(
        start_scroll: f32,
        delta_px: f32,
        max_scroll_px: f32,
        travel_px: f32,
    ) -> f32 {
        if max_scroll_px <= 0.5 || travel_px <= 0.5 {
            return 0.0;
        }
        (start_scroll + (delta_px / travel_px) * max_scroll_px).clamp(0.0, max_scroll_px)
    }

    pub fn scroll_for_track_click(self, click_px: f32, max_scroll_px: f32) -> f32 {
        if !self.scrollable || max_scroll_px <= 0.5 {
            return 0.0;
        }
        let frac = ((click_px - self.thumb_len_px * 0.5) / self.travel_px()).clamp(0.0, 1.0);
        frac * max_scroll_px
    }
}

fn thumb_colors(ds: &DesignSystem, active: bool, scrollable: bool) -> (u32, u32) {
    let dark = ds.is_dark();
    if active {
        ((ds.accent << 8) | 0xe8, (ds.accent << 8) | 0xff)
    } else if scrollable {
        if dark {
            (0xffffff3e, 0xffffff5a)
        } else {
            (0x0f172a42, 0x0f172a62)
        }
    } else if dark {
        (0xffffff16, 0xffffff1c)
    } else {
        (0x0f172a18, 0x0f172a20)
    }
}

/// Recessed vertical scrollbar rail with draggable thumb.
pub(in crate::ui) fn vertical_scrollbar_rail(
    id: impl Into<ElementId>,
    ds: &DesignSystem,
    metrics: ScrollbarMetrics,
    active: bool,
) -> Stateful<gpui::Div> {
    let (fill_col, border_col) = thumb_colors(ds, active, metrics.scrollable);
    let hover_col = if active {
        (ds.accent << 8) | 0xf5
    } else if ds.is_dark() {
        0xffffff68
    } else {
        0x0f172a68
    };
    let thumb_len = (metrics.thumb_len_px - 4.0).max(10.0);
    let thumb_top = (metrics.thumb_offset_px + 2.0).max(2.0);

    div()
        .id(id)
        .relative()
        .w(px(SCROLLBAR_THICKNESS))
        .h_full()
        .flex_shrink_0()
        .bg(rgb(ds.panel_dark))
        .border_l_1()
        .border_color(rgb(ds.frame_border()))
        .overflow_hidden()
        .when(metrics.scrollable, |rail| {
            rail.cursor(if active {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
        })
        .when(!metrics.scrollable, |rail| rail.cursor_default())
        .when(metrics.track_px > 4.0, |rail| {
            rail.child(
                div()
                    .absolute()
                    .left(px(2.5))
                    .top(px(thumb_top))
                    .w(px(SCROLLBAR_THICKNESS - 5.0))
                    .h(px(thumb_len))
                    .rounded(px(3.5))
                    .bg(rgba(fill_col))
                    .border_1()
                    .border_color(rgba(border_col))
                    .when(metrics.scrollable, |thumb| {
                        thumb.hover(move |s| s.bg(rgba(hover_col)))
                    }),
            )
        })
}

/// Recessed horizontal scrollbar rail with draggable thumb.
pub(in crate::ui) fn horizontal_scrollbar_rail(
    id: impl Into<ElementId>,
    ds: &DesignSystem,
    metrics: ScrollbarMetrics,
    active: bool,
) -> Stateful<gpui::Div> {
    let (fill_col, border_col) = thumb_colors(ds, active, metrics.scrollable);
    let hover_col = if active {
        (ds.accent << 8) | 0xf5
    } else if ds.is_dark() {
        0xffffff68
    } else {
        0x0f172a68
    };
    let thumb_len = (metrics.thumb_len_px - 4.0).max(10.0);
    let thumb_left = (metrics.thumb_offset_px + 2.0).max(2.0);

    div()
        .id(id)
        .relative()
        .h(px(SCROLLBAR_THICKNESS))
        .w_full()
        .flex_shrink_0()
        .bg(rgb(ds.panel_dark))
        .border_t_1()
        .border_color(rgb(ds.frame_border()))
        .overflow_hidden()
        .when(metrics.scrollable, |rail| {
            rail.cursor(if active {
                CursorStyle::ClosedHand
            } else {
                CursorStyle::OpenHand
            })
        })
        .when(!metrics.scrollable, |rail| rail.cursor_default())
        .when(metrics.track_px > 4.0, |rail| {
            rail.child(
                div()
                    .absolute()
                    .top(px(2.5))
                    .left(px(thumb_left))
                    .h(px(SCROLLBAR_THICKNESS - 5.0))
                    .w(px(thumb_len))
                    .rounded(px(3.5))
                    .bg(rgba(fill_col))
                    .border_1()
                    .border_color(rgba(border_col))
                    .when(metrics.scrollable, |thumb| {
                        thumb.hover(move |s| s.bg(rgba(hover_col)))
                    }),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_metrics_maps_thumb_drag_and_track_clicks_accurately() {
        let idle = ScrollbarMetrics::compute(400.0, 400.0, 0.0, 0.0);
        assert!(!idle.scrollable);
        assert_eq!(idle.thumb_len_px, 400.0);

        let mid = ScrollbarMetrics::compute(400.0, 400.0, 400.0, 200.0);
        assert!(mid.scrollable);
        assert!((mid.thumb_len_px - 200.0).abs() < 1e-4);
        assert!((mid.thumb_offset_px - 100.0).abs() < 1e-4);
        assert!(mid.hit_thumb(150.0));
        assert!(!mid.hit_thumb(20.0));

        let dragged = ScrollbarMetrics::scroll_for_drag(200.0, 50.0, 400.0, mid.travel_px());
        assert!((dragged - 300.0).abs() < 1e-4);

        let jumped = mid.scroll_for_track_click(300.0, 400.0);
        assert!((jumped - 400.0).abs() < 1e-4);
    }
}
