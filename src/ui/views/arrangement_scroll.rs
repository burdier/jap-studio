//! Ableton-style vertical track scrollbar, horizontal work-zone overview bar, and shared drag math.
use crate::ui::{
    DawApp,
    components::{
        scrollbar::{
            SCROLLBAR_THICKNESS, ScrollbarMetrics, horizontal_scrollbar_rail,
            vertical_scrollbar_rail,
        },
        splitter::SplitDrag,
    },
};
use gpui::{
    Bounds, Context, CursorStyle, Div, MouseButton, MouseDownEvent, Pixels, Point, Size, canvas,
    component::tooltip::Tooltip, div, fill, point, prelude::*, px, rgb, rgba, size,
};

impl DawApp {
    /// Applies any active splitter or scrollbar drag gesture cleanly outside `render.rs`.
    pub(in crate::ui) fn apply_split_drag(
        &mut self,
        drag: SplitDrag,
        position: Point<Pixels>,
        viewport_size: Size<Pixels>,
    ) {
        match drag {
            SplitDrag::Tejer {
                start_x,
                start_width,
                max_width,
            } => {
                let dx = f32::from(position.x) - start_x;
                self.fx.tejer_width =
                    Some((start_width + dx).clamp(210.0_f32.min(max_width), max_width));
            }
            SplitDrag::Explorer {
                start_x,
                start_width,
            } => {
                let dx = f32::from(position.x) - start_x;
                let signed = if self.workspace_presets.explorer_right {
                    -dx
                } else {
                    dx
                };
                self.resize_explorer(start_width + signed, f32::from(viewport_size.width));
            }
            SplitDrag::TrackHeaders {
                start_x,
                start_width,
            } => {
                let dx = f32::from(position.x) - start_x;
                self.ds.track_header_width = (start_width + dx).clamp(140.0, 380.0);
            }
            SplitDrag::DrumWorkspace {
                start_x,
                start_ratio,
            } => {
                let width = (f32::from(viewport_size.width) - self.explorer.width).max(300.0);
                let dx = f32::from(position.x) - start_x;
                let signed = if self.workspace_presets.drum_on_right {
                    -dx
                } else {
                    dx
                };
                self.pattern_editor.workspace_ratio =
                    Some((start_ratio + signed / width).clamp(0.18, 0.88));
            }
            SplitDrag::WorkspaceVertical {
                start_y,
                start_ratio,
            } => {
                let vh = f32::from(viewport_size.height).max(300.0);
                let dy = f32::from(position.y) - start_y;
                self.workspace_split_ratio = (start_ratio + dy / vh).clamp(0.15, 0.85);
            }
            SplitDrag::TransportHeight {
                start_y,
                start_height,
            } => {
                let dy = f32::from(position.y) - start_y;
                self.ds.transport_height = (start_height + dy).clamp(36.0, 68.0);
            }
            SplitDrag::TrackHeight {
                track_id,
                start_y,
                start_height,
            } => {
                let dy = f32::from(position.y) - start_y;
                let next = (start_height + dy).clamp(32.0, 240.0);
                self.track_presentation.entry(track_id).or_default().height = Some(next);
                self.refresh_track_layout();
            }
            SplitDrag::TrackScrollY {
                start_y,
                start_scroll,
                max_scroll,
                travel_px,
            } => {
                let dy = f32::from(position.y) - start_y;
                let next =
                    ScrollbarMetrics::scroll_for_drag(start_scroll, dy, max_scroll, travel_px);
                let mut offset = self.track_scroll.offset();
                offset.y = px(-next);
                self.track_scroll.set_offset(offset);
            }
            SplitDrag::FxScrollY {
                start_y,
                start_scroll,
                max_scroll,
                travel_px,
            } => {
                let dy = f32::from(position.y) - start_y;
                let next =
                    ScrollbarMetrics::scroll_for_drag(start_scroll, dy, max_scroll, travel_px);
                let mut offset = self.fx.rack_scroll.offset();
                offset.y = px(-next);
                self.fx.rack_scroll.set_offset(offset);
            }
            SplitDrag::FxScrollX {
                start_x,
                start_scroll,
                max_scroll,
                travel_px,
            } => {
                let dx = f32::from(position.x) - start_x;
                let next =
                    ScrollbarMetrics::scroll_for_drag(start_scroll, dx, max_scroll, travel_px);
                let mut offset = self.fx.rack_scroll.offset();
                offset.x = px(-next);
                self.fx.rack_scroll.set_offset(offset);
            }
            SplitDrag::ArrangementOverview {
                start_x,
                start_y,
                start_first_beat,
                start_ppb,
                total_beats,
                rail_width,
            } => {
                let dx = f32::from(position.x) - start_x;
                let dy = f32::from(position.y) - start_y;
                self.timeline.pan_and_zoom_from_overview(
                    start_first_beat,
                    start_ppb,
                    total_beats,
                    rail_width,
                    dx,
                    dy,
                );
            }
        }
    }

    /// Right-edge vertical scrollbar for the Arrangement track stack.
    pub(super) fn render_arrangement_vertical_scrollbar(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let bounds = self.track_scroll.bounds();
        let track_h = f32::from(bounds.size.height);
        let max_y = f32::from(self.track_scroll.max_offset().y).max(0.0);
        let scroll_y = (-f32::from(self.track_scroll.offset().y)).clamp(0.0, max_y);
        let metrics = ScrollbarMetrics::compute(track_h, track_h, max_y, scroll_y);
        let active = matches!(self.split_drag, Some(SplitDrag::TrackScrollY { .. }));

        div().h_full().flex_shrink_0().child(
            vertical_scrollbar_rail("arrangement-v-scroll", ds, metrics, active)
                .tooltip(|window, cx| {
                    Tooltip::new("Drag or click to scroll tracks vertically").build(window, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        let bounds = this.track_scroll.bounds();
                        let track_h = f32::from(bounds.size.height);
                        let max_y = f32::from(this.track_scroll.max_offset().y).max(0.0);
                        if max_y <= 0.5 || track_h <= 1.0 {
                            return;
                        }
                        let cur_y = (-f32::from(this.track_scroll.offset().y)).clamp(0.0, max_y);
                        let metrics = ScrollbarMetrics::compute(track_h, track_h, max_y, cur_y);
                        let local_y = f32::from(event.position.y - bounds.top());
                        let start_scroll = if metrics.hit_thumb(local_y) {
                            cur_y
                        } else {
                            let jumped = metrics.scroll_for_track_click(local_y, max_y);
                            let mut off = this.track_scroll.offset();
                            off.y = px(-jumped);
                            this.track_scroll.set_offset(off);
                            jumped
                        };
                        this.split_drag = Some(SplitDrag::TrackScrollY {
                            start_y: f32::from(event.position.y),
                            start_scroll,
                            max_scroll: max_y,
                            travel_px: metrics.travel_px(),
                        });
                        window.focus(&this.focus_handle, cx);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                    let dy = f32::from(event.delta.pixel_delta(px(32.0)).y);
                    let max_y = this.track_scroll.max_offset().y.max(px(0.0));
                    let mut off = this.track_scroll.offset();
                    off.y = (off.y + px(dy)).clamp(-max_y, px(0.0));
                    this.track_scroll.set_offset(off);
                    cx.stop_propagation();
                    cx.notify();
                })),
        )
    }

    /// Bottom Ableton-style Arrangement Overview bar: minimap of clips + draggable pan/zoom frame.
    pub(super) fn render_arrangement_overview_bar(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let canvas_ds = self.ds.clone();
        let (first_beat, visible_beats, total_beats, _) = self.timeline.overview_viewport_window();
        let bar_beats = self.timeline.meter.beats_per_bar().max(1.0);
        let start_bar = (first_beat / bar_beats).floor() as i64 + 1;
        let end_bar = ((first_beat + visible_beats) / bar_beats)
            .ceil()
            .max(start_bar as f64) as i64;
        let active = matches!(self.split_drag, Some(SplitDrag::ArrangementOverview { .. }));
        let clip_spans = self.timeline.overview_clip_spans();
        let track_count = self.tracks.len().max(1);
        let playhead = self.timeline.visual_playhead();
        let edit_beat = self.timeline.visual_edit_beat();
        let left_label = format!("Bars {start_bar}–{end_bar} · Fit");

        div()
            .h(px(18.0))
            .flex_shrink_0()
            .flex()
            .child(
                div()
                    .id("arrangement-overview-fit")
                    .w(px(ds.track_header_width))
                    .h_full()
                    .flex_shrink_0()
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_between()
                    .bg(rgb(ds.panel_dark))
                    .border_x_1()
                    .border_b_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_size(px(ds.font_size_xs - 1.0))
                    .text_color(rgb(ds.muted))
                    .cursor_pointer()
                    .hover(|s| s.text_color(rgb(ds.text)).bg(rgb(ds.panel_hover)))
                    .tooltip(|window, cx| {
                        Tooltip::new("Click to fit the full arrangement in view").build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.timeline.fit_arrangement_to_content();
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(left_label),
            )
            .child(div().w(px(7.0)).h_full().flex_shrink_0().bg(rgb(ds.gutter_color())))
            .child(
                div()
                    .id("arrangement-overview-rail")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .bg(rgb(ds.panel_dark))
                    .border_x_1()
                    .border_b_1()
                    .border_color(rgb(ds.frame_border()))
                    .overflow_hidden()
                    .cursor(if active {
                        CursorStyle::ClosedHand
                    } else {
                        CursorStyle::OpenHand
                    })
                    .tooltip(|window, cx| {
                        Tooltip::new(
                            "Drag left/right to move work zone · Drag up/down to zoom · Double-click to fit all",
                        )
                        .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            if event.click_count >= 2 {
                                this.timeline.fit_arrangement_to_content();
                                window.focus(&this.focus_handle, cx);
                                cx.stop_propagation();
                                cx.notify();
                                return;
                            }
                            let lanes = this.timeline.lanes_bounds();
                            let rail_w = f32::from(lanes.size.width).max(1.0);
                            let (first, vis, total, ppb) = this.timeline.overview_viewport_window();
                            let local_x = f32::from(event.position.x - lanes.left());
                            let thumb_left = ((first / total) * f64::from(rail_w)) as f32;
                            let thumb_w = ((vis / total) * f64::from(rail_w)).max(20.0).min(f64::from(rail_w)) as f32;
                            let start_first = if local_x >= thumb_left && local_x <= thumb_left + thumb_w {
                                first
                            } else {
                                this.timeline.jump_overview_to_fraction(
                                    f64::from(local_x) / f64::from(rail_w),
                                    total,
                                );
                                this.timeline.overview_viewport_window().0
                            };
                            this.split_drag = Some(SplitDrag::ArrangementOverview {
                                start_x: f32::from(event.position.x),
                                start_y: f32::from(event.position.y),
                                start_first_beat: start_first,
                                start_ppb: ppb,
                                total_beats: total,
                                rail_width: rail_w,
                            });
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                        let _ = this
                            .timeline
                            .scroll(event, crate::ui::timeline::TimelineArea::Ruler);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .child(
                        canvas(
                            |bounds, _, _| bounds,
                            move |bounds, _, window, _| {
                                let w = f32::from(bounds.size.width).max(1.0);
                                let h = f32::from(bounds.size.height).max(1.0);
                                let total = total_beats.max(1.0);
                                let row_h = ((h - 4.0) / track_count as f32).clamp(1.5, 4.0);
                                for &(s, e, track) in &clip_spans {
                                    let x0 = ((s / total) * f64::from(w)).clamp(0.0, f64::from(w)) as f32;
                                    let x1 = ((e / total) * f64::from(w)).clamp(0.0, f64::from(w)) as f32;
                                    let y = 2.0 + (track as f32 / track_count as f32) * (h - 4.0 - row_h).max(0.0);
                                    let color = canvas_ds.track_color(track);
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(bounds.left() + px(x0), bounds.top() + px(y)),
                                            size(px((x1 - x0).max(2.0)), px(row_h)),
                                        ),
                                        rgba((color << 8) | 0xb8),
                                    ));
                                }
                                let cursor_x = ((edit_beat / total) * f64::from(w)).clamp(0.0, f64::from(w)) as f32;
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(bounds.left() + px(cursor_x), bounds.top() + px(1.0)),
                                        size(px(1.2), px((h - 2.0).max(1.0))),
                                    ),
                                    rgba((canvas_ds.accent << 8) | 0xc0),
                                ));
                                if let Some(ph) = playhead {
                                    let px_x = ((ph / total) * f64::from(w)).clamp(0.0, f64::from(w)) as f32;
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(bounds.left() + px(px_x), bounds.top() + px(1.0)),
                                            size(px(1.5), px((h - 2.0).max(1.0))),
                                        ),
                                        rgba((canvas_ds.success << 8) | 0xf0),
                                    ));
                                }
                                let thumb_w = ((visible_beats / total) * f64::from(w)).max(20.0).min(f64::from(w)) as f32;
                                let max_left = (w - thumb_w).max(0.0);
                                let thumb_x = (((first_beat / total) * f64::from(w)) as f32).clamp(0.0, max_left);
                                let frame_color = if active { canvas_ds.accent } else { canvas_ds.text };
                                window.paint_quad(
                                    fill(
                                        Bounds::new(
                                            point(bounds.left() + px(thumb_x), bounds.top() + px(1.5)),
                                            size(px(thumb_w), px((h - 3.0).max(2.0))),
                                        ),
                                        rgba((frame_color << 8) | if active { 0x36 } else { 0x20 }),
                                    )
                                    .corner_radii(px(2.5))
                                    .border_widths(px(1.2))
                                    .border_color(rgba((frame_color << 8) | if active { 0xf0 } else { 0x9c })),
                                );
                            },
                        )
                        .size_full(),
                    ),
            )
            .child(
                div()
                    .w(px(SCROLLBAR_THICKNESS))
                    .h_full()
                    .flex_shrink_0()
                    .bg(rgb(ds.panel_dark))
                    .border_b_1()
                    .border_l_1()
                    .border_color(rgb(ds.frame_border())),
            )
    }

    /// Wraps an FX Rack scroll surface with Ableton-style vertical and horizontal scrollbars.
    pub(super) fn wrap_fx_rack_scrollbars(
        &self,
        content: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let bounds = self.fx.rack_scroll.bounds();
        let max_off = self.fx.rack_scroll.max_offset();
        let cur_off = self.fx.rack_scroll.offset();
        let view_h = f32::from(bounds.size.height);
        let view_w = f32::from(bounds.size.width);
        let max_y = f32::from(max_off.y).max(0.0);
        let max_x = f32::from(max_off.x).max(0.0);
        let scroll_y = (-f32::from(cur_off.y)).clamp(0.0, max_y);
        let scroll_x = (-f32::from(cur_off.x)).clamp(0.0, max_x);
        let v_metrics = ScrollbarMetrics::compute(view_h, view_h, max_y, scroll_y);
        let h_metrics = ScrollbarMetrics::compute(view_w, view_w, max_x, scroll_x);
        let v_active = matches!(self.split_drag, Some(SplitDrag::FxScrollY { .. }));
        let h_active = matches!(self.split_drag, Some(SplitDrag::FxScrollX { .. }));

        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .flex()
                    .overflow_hidden()
                    .child(content)
                    .child(
                        vertical_scrollbar_rail("fx-rack-v-scroll", ds, v_metrics, v_active)
                            .tooltip(|window, cx| {
                                Tooltip::new("Drag or scroll to move FX rack vertically")
                                    .build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                    let b = this.fx.rack_scroll.bounds();
                                    let h = f32::from(b.size.height);
                                    let max_y =
                                        f32::from(this.fx.rack_scroll.max_offset().y).max(0.0);
                                    if max_y <= 0.5 || h <= 1.0 {
                                        return;
                                    }
                                    let cur_y = (-f32::from(this.fx.rack_scroll.offset().y))
                                        .clamp(0.0, max_y);
                                    let m = ScrollbarMetrics::compute(h, h, max_y, cur_y);
                                    let local_y = f32::from(event.position.y - b.top());
                                    let start_scroll = if m.hit_thumb(local_y) {
                                        cur_y
                                    } else {
                                        let jumped = m.scroll_for_track_click(local_y, max_y);
                                        let mut off = this.fx.rack_scroll.offset();
                                        off.y = px(-jumped);
                                        this.fx.rack_scroll.set_offset(off);
                                        jumped
                                    };
                                    this.split_drag = Some(SplitDrag::FxScrollY {
                                        start_y: f32::from(event.position.y),
                                        start_scroll,
                                        max_scroll: max_y,
                                        travel_px: m.travel_px(),
                                    });
                                    window.focus(&this.focus_handle, cx);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .child(
                div()
                    .h(px(SCROLLBAR_THICKNESS))
                    .flex_shrink_0()
                    .flex()
                    .child(
                        div().flex_1().min_w_0().h_full().child(
                            horizontal_scrollbar_rail("fx-rack-h-scroll", ds, h_metrics, h_active)
                                .tooltip(|window, cx| {
                                    Tooltip::new(
                                        "Drag or Shift+scroll to pan FX chain horizontally",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                                        let b = this.fx.rack_scroll.bounds();
                                        let w = f32::from(b.size.width);
                                        let max_x =
                                            f32::from(this.fx.rack_scroll.max_offset().x).max(0.0);
                                        if max_x <= 0.5 || w <= 1.0 {
                                            return;
                                        }
                                        let cur_x = (-f32::from(this.fx.rack_scroll.offset().x))
                                            .clamp(0.0, max_x);
                                        let m = ScrollbarMetrics::compute(w, w, max_x, cur_x);
                                        let local_x = f32::from(event.position.x - b.left());
                                        let start_scroll = if m.hit_thumb(local_x) {
                                            cur_x
                                        } else {
                                            let jumped = m.scroll_for_track_click(local_x, max_x);
                                            let mut off = this.fx.rack_scroll.offset();
                                            off.x = px(-jumped);
                                            this.fx.rack_scroll.set_offset(off);
                                            jumped
                                        };
                                        this.split_drag = Some(SplitDrag::FxScrollX {
                                            start_x: f32::from(event.position.x),
                                            start_scroll,
                                            max_scroll: max_x,
                                            travel_px: m.travel_px(),
                                        });
                                        window.focus(&this.focus_handle, cx);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                    )
                    .child(
                        div()
                            .w(px(SCROLLBAR_THICKNESS))
                            .h_full()
                            .flex_shrink_0()
                            .bg(rgb(ds.panel_dark))
                            .border_t_1()
                            .border_l_1()
                            .border_color(rgb(ds.frame_border())),
                    ),
            )
    }

    pub(super) fn scroll_fx_rack(&mut self, event: &gpui::ScrollEvent) {
        let delta = event.delta.pixel_delta(px(28.0));
        let max_off = self.fx.rack_scroll.max_offset();
        let max_x = max_off.x.max(px(0.0));
        let max_y = max_off.y.max(px(0.0));
        let mut off = self.fx.rack_scroll.offset();
        let horizontal_mode = event.modifiers.shift
            || (f32::from(max_y) <= 1.0
                && f32::from(max_x) > 1.0
                && f32::from(delta.x).abs() < f32::from(delta.y).abs());
        if horizontal_mode {
            off.x = (off.x + delta.x + delta.y).clamp(-max_x, px(0.0));
        } else {
            off.x = (off.x + delta.x).clamp(-max_x, px(0.0));
            off.y = (off.y + delta.y).clamp(-max_y, px(0.0));
        }
        self.fx.rack_scroll.set_offset(off);
    }

    pub(super) fn render_arrangement_scrollbar_spacer(&self) -> Div {
        div()
            .w(px(SCROLLBAR_THICKNESS))
            .h_full()
            .flex_shrink_0()
            .bg(rgb(self.ds.panel_dark))
            .border_y_1()
            .border_l_1()
            .border_color(rgb(self.ds.frame_border()))
    }

    pub(super) fn render_crossfade_controls(
        &self,
        from: &crate::audio::AudioClip,
        to: &crate::audio::AudioClip,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let ds = &self.ds;
        use crate::ui::components::slider::param_slider;
        use std::rc::Rc;
        let (a, b) = (from.id, to.id);
        let link = to.processing.edit.crossfade;
        let center = link
            .filter(|fade| fade.from == from.crossfade_root())
            .map(|fade| fade.center);
        let mut controls = div()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_1()
            .flex_shrink_0()
            .bg(rgb(ds.panel_dark))
            .text_xs();
        let title = if (from.start_beat, from.end_beat(self.timeline.tempo.bpm()))
            > (to.start_beat, to.end_beat(self.timeline.tempo.bpm()))
        {
            format!("{} → {}", to.name, from.name)
        } else {
            format!("{} → {}", from.name, to.name)
        };
        if let Some(value) = center {
            controls = controls.child(param_slider(
                ds,
                "Crossfade center".into(),
                format!("{value} %"),
                f32::from(value) / 100.,
                Rc::new(cx.listener(move |s, &fraction: &f32, _, cx| {
                    s.set_crossfade(a, b, Some((fraction * 100.).round() as u8));
                    cx.notify();
                })),
                Rc::new(cx.listener(move |s, _: &(), _, cx| {
                    s.set_crossfade(a, b, Some(50));
                    cx.notify();
                })),
            ));
        }
        controls = controls.child(
            div()
                .id("crossfade-switch")
                .cursor_pointer()
                .px_2()
                .py_1()
                .bg(rgb(ds.panel_hover))
                .text_color(rgb(ds.cyan))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |s, _, _, cx| {
                        s.set_crossfade(a, b, center.is_none().then_some(50));
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(if center.is_some() {
                    "Remove crossfade"
                } else if link.is_some() {
                    "Replace crossfade"
                } else {
                    "Create crossfade"
                }),
        );
        controls.child(div().text_color(rgb(ds.muted)).child(title))
    }
}
