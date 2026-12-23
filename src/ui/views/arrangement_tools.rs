//! Fixed-width Arrangement tools. Use embedded icons so font coverage never hides an action.
use crate::ui::{
    DawApp, DesignSystem, components::button::choice_control, design::blend_color,
    timeline::viewport::ArrangementSnap,
};
use elevate::musical::time::PPQ;
use gpui::{
    Context, Div, MouseButton, MouseDownEvent, component::tooltip::Tooltip, div, prelude::*, px,
    rgb, svg,
};

macro_rules! icon {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/icons/toolbar/", $name, ".svg"))
    };
}

fn tool(ds: &DesignSystem, glyph: &'static [u8], label: &str, active: bool) -> Div {
    let ink = if active {
        ds.focus_ink()
    } else {
        blend_color(ds.text, ds.muted, 25)
    };
    let narrow = ds.track_header_width < 180.;
    choice_control(ds, active, ds.accent)
        .h(px(21.))
        .min_w(px(if narrow { 18. } else { 23. }))
        .px(px(if narrow { 2. } else { 4. }))
        .py_0()
        .rounded(px(4.))
        .text_size(px(ds.caption().clamp(10., 11.5)))
        .text_color(rgb(ink))
        .when(!active, |b| b.bg(rgb(ds.panel_dark)))
        .child(svg().data(glyph).size(px(13.)).text_color(rgb(ink)))
        .when(!label.is_empty(), |b| b.child(label.to_owned()))
}

impl DawApp {
    pub(super) fn toggle_region_tool(&mut self) {
        if !self.timeline.region_tool && self.timeline.automation_mode {
            self.toggle_automation_mode();
        }
        self.timeline.region_tool = !self.timeline.region_tool;
        if self.timeline.region_tool {
            self.paint_sample.active = false;
            self.paint_sample.stroke = None;
            self.timeline.paint_preview = None;
        }
        self.status_message = if self.timeline.region_tool {
            "Region · Drag to select time · Ctrl+L loop · Ctrl+Shift+D duplicate".into()
        } else {
            "Normal Selection tool".into()
        };
    }

    pub(super) fn arrangement_tools(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let w = ds.track_header_width;
        let has_region = self.timeline.active_region_ticks().is_some();
        let group = || {
            div()
                .flex()
                .items_center()
                .gap(px(if w < 180. { 2. } else { 3. }))
        };
        let editing = group()
            .child(
                tool(
                    ds,
                    icon!("dashed-square"),
                    if w >= 185. { "Region" } else { "" },
                    self.timeline.region_tool,
                )
                .id("arrangement-region-tool")
                .tooltip(|w, cx| {
                    Tooltip::new("Region · Drag across tracks to select time").build(w, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_region_tool();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .child(
                tool(
                    ds,
                    icon!("flag"),
                    if w >= 312. { "Marker" } else { "" },
                    false,
                )
                .id("new-arrangement-marker")
                .tooltip(|w, cx| {
                    Tooltip::new("Set locator at cursor or region start · Ctrl+Shift+M")
                        .build(w, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        let beat = this
                            .timeline
                            .active_region_ticks()
                            .map(|(s, _)| s as f64 / PPQ as f64)
                            .unwrap_or_else(|| this.timeline.edit_beat());
                        this.edit_arrangement_marker(beat, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .when(has_region, |g| {
                g.child(
                    tool(ds, icon!("edit-copy"), "", false)
                        .id("region-action-dup-time")
                        .tooltip(|w, cx| Tooltip::new("Duplicate time · Ctrl+Shift+D").build(w, cx))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.duplicate_arrangement_time();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            });
        let automation = group()
            .child(
                tool(
                    ds,
                    icon!("draw-polyline"),
                    if w >= 265. {
                        "Automation"
                    } else if w >= 220. {
                        "Auto"
                    } else {
                        ""
                    },
                    self.timeline.automation_mode,
                )
                .id("arrangement-automation-toggle")
                .tooltip(|w, cx| {
                    Tooltip::new("Automation · Ctrl+Shift+A · Right-click to choose a parameter")
                        .build(w, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.toggle_automation_mode();
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        this.open_automation_picker(this.cursor_row, event.position, window, cx);
                        cx.stop_propagation();
                    }),
                ),
            )
            .child(
                tool(
                    ds,
                    icon!("chain-link"),
                    "",
                    self.timeline.automation_follow_clips,
                )
                .id("arrangement-follow-automation")
                .tooltip(|w, cx| Tooltip::new("Move automation with clips").build(w, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.timeline.automation_follow_clips =
                            !this.timeline.automation_follow_clips;
                        this.status_message = if this.timeline.automation_follow_clips {
                            "Automation follows clips: ON".into()
                        } else {
                            "Automation follows clips: OFF".into()
                        };
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .child(
                tool(ds, icon!("crosshair"), "", self.timeline.follow_playhead)
                    .id("arrangement-follow-playhead")
                    .tooltip(|w, cx| Tooltip::new("Follow playhead during playback").build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.timeline.follow_playhead = !this.timeline.follow_playhead;
                            if this.timeline.follow_playhead {
                                this.timeline.follow_arrangement_playhead();
                            }
                            this.status_message = if this.timeline.follow_playhead {
                                "Timeline: Follow playhead ON".into()
                            } else {
                                "Timeline: Follow playhead OFF".into()
                            };
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        div()
            .w_full()
            .flex()
            .items_center()
            .justify_between()
            .px(px(if w < 180. { 3. } else { 6. }))
            .child(editing)
            .child(automation)
    }

    pub(super) fn arrangement_view_tools(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let w = ds.track_header_width;
        let focused = self.timeline.focused_audio.is_some();
        let repeat =
            self.timeline.time_selection.is_none() && self.timeline.active_region_ticks().is_some();
        let tight = w < 180.;
        let snap = self.timeline.snap;
        let zoom = self.timeline.wave_zoom();
        let adjust =
            |id: &'static str, glyph, factor, tip: &'static str, cx: &mut Context<Self>| {
                tool(ds, glyph, "", false)
                    .id(id)
                    .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.timeline.change_wave_zoom(factor);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            };
        div()
            .flex()
            .w_full()
            .justify_between()
            .items_center()
            .px(px(if tight { 1. } else { 6. }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if tight { 0. } else { 2. }))
                    .when(w >= 235., |row| {
                        row.child(
                            svg()
                                .data(icon!("wave"))
                                .size(px(15.))
                                .mr(px(3.))
                                .text_color(rgb(ds.muted)),
                        )
                    })
                    .child(adjust(
                        "wave-minus",
                        icon!("minus"),
                        0.5,
                        "Reduce waveform height",
                        cx,
                    ))
                    .when(!tight || !repeat || !focused, |row| {
                        row.child(
                            div()
                                .id("wave-height-reset")
                                .w(px(if tight { 24. } else { 30. }))
                                .h(px(20.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(10.5))
                                .text_color(rgb(ds.text))
                                .cursor_pointer()
                                .tooltip(|w, cx| {
                                    Tooltip::new("Waveform height · Click to reset").build(w, cx)
                                })
                                .child(format!("{zoom}×"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.timeline.change_wave_zoom(1. / zoom);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .child(adjust(
                        "wave-plus",
                        icon!("plus"),
                        2.,
                        "Increase waveform height",
                        cx,
                    ))
                    .when(focused, |row| {
                        row.child(
                            tool(ds, icon!("zoom-fit"), "", false)
                                .id("arrangement-zoom-clip")
                                .tooltip(|w, cx| {
                                    Tooltip::new("Fit selected clip in view").build(w, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.timeline.zoom_to_clip();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(if tight { 0. } else { 3. }))
                    .child(
                        tool(
                            ds,
                            icon!("magnet"),
                            if w >= 330. { "Snap" } else { "" },
                            snap != ArrangementSnap::Off,
                        )
                        .id("arrangement-snap-toggle")
                        .tooltip(|w, cx| {
                            Tooltip::new(
                                "Snap to grid · Ctrl/Cmd bypasses snap while dragging clips",
                            )
                            .build(w, cx)
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.timeline.toggle_snap();
                                this.status_message =
                                    format!("Grid snap: {}", this.timeline.snap.label());
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        choice_control(ds, false, ds.accent)
                            .h(px(21.))
                            .px(px(2.))
                            .w(px(if tight { 30. } else { 38. }))
                            .text_size(px(10.5))
                            .id("arrangement-snap-grid")
                            .tooltip(|w, cx| {
                                Tooltip::new(
                                    "Grid resolution · Click to cycle · Right-click for Auto",
                                )
                                .build(w, cx)
                            })
                            .child(snap.label())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.timeline.cycle_snap();
                                    this.status_message =
                                        format!("Grid snap: {}", this.timeline.snap.label());
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .on_mouse_down(
                                MouseButton::Right,
                                cx.listener(|this, _, _, cx| {
                                    this.timeline.snap =
                                        crate::ui::timeline::viewport::ArrangementSnap::Auto;
                                    this.status_message = "Grid snap: Auto".into();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when(repeat, |row| row.child(self.repeat_button(false, cx))),
            )
    }

    pub(super) fn arrangement_add_buttons(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let w = ds.track_header_width;
        let add = |glyph, label| {
            tool(ds, glyph, if w >= 264. { label } else { "" }, false)
                .flex_1()
                .h_full()
        };
        div()
            .mx(px(6.))
            .mt(px(6.))
            .h(px(24.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(4.))
            .child(
                add(icon!("plus"), "Track")
                    .id("arrangement-add-track-footer")
                    .tooltip(|w, cx| Tooltip::new("Add audio track").build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.insert_audio_track_at_end();
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                add(icon!("piano"), "Vitalis")
                    .id("arrangement-add-synth-footer")
                    .tooltip(|w, cx| Tooltip::new("Add Vitalis track").build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.insert_audio_track_at_end();
                            if this.track_accepts_clips(this.cursor_row) {
                                this.add_synth(this.cursor_row);
                            }
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                add(icon!("circuit"), "Lab 440")
                    .id("arrangement-add-lab440")
                    .tooltip(|w, cx| Tooltip::new("Add Lab 440 circuit synth").build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            let count = this.tracks.len();
                            this.insert_audio_track_at_end();
                            if this.tracks.len() > count
                                && this.track_accepts_clips(this.cursor_row)
                            {
                                this.add_lab440(this.cursor_row);
                            }
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                add(icon!("app-grid"), "Browse")
                    .id("arrangement-add-vst-footer")
                    .tooltip(|w, cx| {
                        Tooltip::new("Open instrument, effect and action palette").build(w, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            this.open_palette();
                            window.focus(&this.focus_handle, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }
}
