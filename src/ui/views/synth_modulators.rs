//! Vital-style modulation rack: drag/arm source handles, LFOs, macros, and active routes.
use super::synth_knob::VitalKnobConfig;
use crate::ui::{
    DawApp,
    components::button::pill_button,
    synth_curves::sample_lfo_preview,
    synth_mods::{
        SynthCanvasDrag, SynthModDrag, mod_source_color, mod_source_short, source_route_count,
    },
};
use elevate::devices::synth::{LfoShape, ModSource, ModTarget, param};
use gpui::{
    Bounds, Context, Corners, Div, Edges, FontWeight, IntoElement, MouseButton, MouseDownEvent,
    canvas, component::tooltip::Tooltip, div, fill, point, prelude::*, px, quad, rgb, rgba, size,
};

impl DawApp {
    pub(super) fn render_vital_mod_rack(&self, active_notes: usize, cx: &mut Context<Self>) -> Div {
        div()
            .w(px(372.))
            .min_w(px(330.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .child(self.render_vital_envelopes_card(active_notes, cx))
            .child(self.render_vital_lfos_card(cx))
            .child(self.render_vital_sources_macros_card(cx))
    }

    pub(super) fn render_mod_source_handle(
        &self,
        id: &'static str,
        source: ModSource,
        text: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let matrix = &self.synth.params.voice.matrix;
        let routes = source_route_count(matrix, source);
        let color = mod_source_color(source, ds);
        let armed = self.synth_ui.armed_mod_source == Some(source);
        let label_text = if routes > 0 {
            format!("⋮⋮ {text} ({routes})")
        } else {
            format!("⋮⋮ {text}")
        };
        let drag_item = SynthModDrag {
            source,
            label: mod_source_short(source),
            color,
            bg: ds.panel_dark,
        };
        div()
            .id(id)
            .px(px(6.))
            .py(px(2.))
            .rounded(px(3.))
            .bg(if armed {
                rgba((color << 8) | 0x42)
            } else if routes > 0 {
                rgba((color << 8) | 0x1e)
            } else {
                rgb(ds.bg)
            })
            .border_1()
            .border_color(if armed {
                rgb(color)
            } else if routes > 0 {
                rgba((color << 8) | 0x88)
            } else {
                rgb(ds.border)
            })
            .hover(|s| s.bg(rgba((color << 8) | 0x2c)).border_color(rgb(color)))
            .text_size(px(9.5))
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(if armed || routes > 0 { color } else { ds.text }))
            .cursor(gpui::CursorStyle::OpenHand)
            .tooltip(move |window, cx| {
                Tooltip::new("Drag onto any knob to modulate, or click to arm target selection")
                    .build(window, cx)
            })
            .child(label_text)
            .on_drag(drag_item, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    if this.synth_ui.armed_mod_source == Some(source) {
                        this.synth_ui.armed_mod_source = None;
                        this.status_message = "Mod mapping cancelled".into();
                    } else {
                        this.synth_ui.armed_mod_source = Some(source);
                        this.synth_ui.knob_mod_menu = None;
                        this.status_message = format!(
                            "Mapping {} → click any highlighted knob (Shift: keep armed · Esc: cancel)",
                            source.label()
                        );
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    fn render_vital_lfos_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let vp = &self.synth.params.voice;
        let lfo_idx = self.synth_ui.selected_lfo.min(1);
        let lfo_source = if lfo_idx == 0 {
            ModSource::Lfo1
        } else {
            ModSource::Lfo2
        };
        let (shape, rate, sync, retrig, shape_pid, rate_pid, sync_pid, retrig_pid) = if lfo_idx == 0
        {
            (
                vp.lfo1_shape,
                vp.lfo1_rate,
                vp.lfo1_sync,
                vp.lfo1_retrigger,
                param::LFO1_SHAPE,
                param::LFO1_RATE,
                param::LFO1_SYNC,
                param::LFO1_RETRIGGER,
            )
        } else {
            (
                vp.lfo2_shape,
                vp.lfo2_rate,
                vp.lfo2_sync,
                vp.lfo2_retrigger,
                param::LFO2_SHAPE,
                param::LFO2_RATE,
                param::LFO2_SYNC,
                param::LFO2_RETRIGGER,
            )
        };
        let hz = if sync {
            const MULT: [f32; 8] = [0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0];
            let idx = ((rate * 7.0).round() as usize).min(7);
            (self.timeline.tempo.bpm() as f32 / 60.0) * MULT[idx]
        } else {
            0.05 * (320.0_f32).powf(rate)
        };
        let rate_tag = if sync {
            const SYNC_NAMES: [&str; 8] =
                ["4/1", "2/1", "1/1", "1/2", "1/4", "1/8", "1/16", "1/32"];
            SYNC_NAMES[((rate * 7.0).round() as usize).min(7)].to_string()
        } else {
            format!("{hz:.2} Hz")
        };
        let live_phase = self
            .synth_ui
            .lfo_epoch
            .map_or(0.0, |t| (t.elapsed().as_secs_f32() * hz).fract());
        let color = mod_source_color(lfo_source, ds);
        let bg_col = ds.arrangement_surface();
        let border_col = ds.border;
        let bg_node = ds.bg;
        let lfo_canvas = div()
            .w_full()
            .h(px(64.))
            .rounded(px(ds.radius_sm))
            .bg(rgb(bg_col))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let w = f32::from(bounds.size.width).max(1.0);
                        let h = f32::from(bounds.size.height).max(1.0);
                        let mid = h * 0.5;
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left(), bounds.top() + px(mid)),
                                size(bounds.size.width, px(1.0)),
                            ),
                            rgba((border_col << 8) | 0x60),
                        ));
                        let cols = 72usize;
                        let dx = w / cols as f32;
                        for i in 0..cols {
                            let u = (i as f32 / (cols - 1) as f32) * 2.0;
                            let val = sample_lfo_preview(shape, u);
                            let y = mid - val * (mid - 6.0);
                            let prev = if i > 0 {
                                let pu = ((i - 1) as f32 / (cols - 1) as f32) * 2.0;
                                mid - sample_lfo_preview(shape, pu) * (mid - 6.0)
                            } else {
                                y
                            };
                            let fill_top = y.min(mid);
                            let fill_h = (y - mid).abs().max(1.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(fill_top),
                                    ),
                                    size(px(dx.max(1.2)), px(fill_h)),
                                ),
                                rgba((color << 8) | 0x26),
                            ));
                            let seg_top = y.min(prev);
                            let seg_h = (y - prev).abs().max(2.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(seg_top - 0.5),
                                    ),
                                    size(px((dx + 0.8).max(1.8)), px(seg_h)),
                                ),
                                rgb(color),
                            ));
                        }
                        let px_x = (live_phase * 0.5 * w).clamp(3.0, w - 3.0);
                        let p_val = sample_lfo_preview(shape, live_phase);
                        let py_y = mid - p_val * (mid - 6.0);
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left() + px(px_x), bounds.top() + px(2.0)),
                                size(px(1.5), px(h - 4.0)),
                            ),
                            rgba((color << 8) | 0x80),
                        ));
                        window.paint_quad(quad(
                            Bounds::new(
                                point(
                                    bounds.left() + px(px_x - 4.0),
                                    bounds.top() + px(py_y - 4.0),
                                ),
                                size(px(8.0), px(8.0)),
                            ),
                            Corners::all(px(4.0)),
                            rgb(color),
                            Edges::all(px(1.0)),
                            rgb(bg_node),
                            gpui::BorderStyle::default(),
                        ));
                    },
                )
                .size_full(),
            );

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap_1()
                    .child(div().flex().items_center().gap_1().children(
                        [(0, "LFO 1"), (1, "LFO 2")].into_iter().map(|(idx, t)| {
                            pill_button(ds, t, lfo_idx == idx, color)
                                .id(("vital-lfo-tab", idx))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.synth_ui.selected_lfo = idx;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                    ))
                    .child(self.render_mod_source_handle(
                        if lfo_idx == 0 {
                            "lfo1-drag-handle"
                        } else {
                            "lfo2-drag-handle"
                        },
                        lfo_source,
                        if lfo_idx == 0 { "MAP LFO1" } else { "MAP LFO2" },
                        cx,
                    )),
            )
            .child(lfo_canvas)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.step_selector(
                                if lfo_idx == 0 {
                                    "vital-lfo1-shape"
                                } else {
                                    "vital-lfo2-shape"
                                },
                                shape.label(),
                                color,
                                cx,
                                move |this, delta| {
                                    let cur =
                                        this.synth.params.get_param(shape_pid).round() as isize;
                                    let next =
                                        (cur + delta).rem_euclid(LfoShape::ALL.len() as isize);
                                    this.set_synth_voice_param(shape_pid, next as f32);
                                },
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex()
                                            .gap_1()
                                            .child(
                                                pill_button(ds, "BPM", sync, ds.cyan)
                                                    .id(("vital-lfo-sync", lfo_idx))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            let cur = this
                                                                .synth
                                                                .params
                                                                .get_param(sync_pid)
                                                                >= 0.5;
                                                            this.set_synth_voice_param(
                                                                sync_pid,
                                                                if cur { 0.0 } else { 1.0 },
                                                            );
                                                            cx.stop_propagation();
                                                            cx.notify();
                                                        }),
                                                    ),
                                            )
                                            .child(
                                                pill_button(ds, "RETRIG", retrig, ds.accent)
                                                    .id(("vital-lfo-retrig", lfo_idx))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            let cur = this
                                                                .synth
                                                                .params
                                                                .get_param(retrig_pid)
                                                                >= 0.5;
                                                            this.set_synth_voice_param(
                                                                retrig_pid,
                                                                if cur { 0.0 } else { 1.0 },
                                                            );
                                                            cx.stop_propagation();
                                                            cx.notify();
                                                        }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .font_family("monospace")
                                            .text_size(px(9.5))
                                            .text_color(rgb(color))
                                            .child(rate_tag),
                                    ),
                            ),
                    )
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: rate_pid,
                            label: "RATE",
                            hint: if sync { "Sync" } else { "Hz" },
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.35,
                            bipolar: false,
                            color,
                            diameter: 24.,
                            width: 68.,
                        },
                        cx,
                    )),
            )
    }

    fn render_vital_sources_macros_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let matrix = &self.synth.params.voice.matrix;
        let active_routes: Vec<(usize, _)> = matrix
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, s)| {
                s.source != ModSource::None && s.target != ModTarget::None && s.amount.abs() > 0.005
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(9.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.accent))
                            .child("MODIFIERS & MACROS"),
                    )
                    .child(
                        div()
                            .text_size(px(8.5))
                            .text_color(rgb(ds.muted))
                            .child("Drag onto any knob · Right-click knob"),
                    ),
            )
            .child(
                div().flex().flex_wrap().gap(px(4.)).children(
                    [
                        (ModSource::Velocity, "VEL", "src-vel"),
                        (ModSource::Keytrack, "KEY", "src-key"),
                        (ModSource::ModWheel, "MOD", "src-mod"),
                        (ModSource::Random, "RND", "src-rnd"),
                        (ModSource::Tone, "TON", "src-ton"),
                        (ModSource::Shape, "SHP", "src-shp"),
                        (ModSource::Body, "BDY", "src-bdy"),
                        (ModSource::Motion, "MOT", "src-mot"),
                        (ModSource::Distance, "DST", "src-dst"),
                    ]
                    .into_iter()
                    .map(|(src, short, id)| self.render_mod_source_handle(id, src, short, cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_1()
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::SHAPE,
                            label: "SHAPE",
                            hint: "Macro",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.45,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 22.,
                            width: 64.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::BODY,
                            label: "BODY",
                            hint: "Density",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.55,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 22.,
                            width: 64.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::MOTION,
                            label: "MOTION",
                            hint: "Drift",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.30,
                            bipolar: false,
                            color: ds.cyan,
                            diameter: 22.,
                            width: 64.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::TOUCH,
                            label: "TOUCH",
                            hint: "Vel",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.55,
                            bipolar: false,
                            color: 0xa78bfa,
                            diameter: 22.,
                            width: 64.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::DISTANCE,
                            label: "SPACE",
                            hint: "Room",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.25,
                            bipolar: false,
                            color: ds.cyan,
                            diameter: 22.,
                            width: 64.,
                        },
                        cx,
                    )),
            )
            .when(!active_routes.is_empty(), |card| {
                card.child(
                    div()
                        .pt_1()
                        .border_t_1()
                        .border_color(rgb(ds.border))
                        .flex()
                        .flex_wrap()
                        .gap(px(4.))
                        .children(active_routes.into_iter().take(6).map(|(slot, s)| {
                            let c = mod_source_color(s.source, ds);
                            div()
                                .id(("vital-quick-mod", slot))
                                .px(px(5.))
                                .py(px(1.))
                                .rounded(px(3.))
                                .bg(rgba((c << 8) | 0x1a))
                                .border_1()
                                .border_color(rgba((c << 8) | 0x66))
                                .text_size(px(8.5))
                                .text_color(rgb(c))
                                .cursor(gpui::CursorStyle::ResizeUpDown)
                                .tooltip(|window, cx| {
                                    Tooltip::new("Drag up/down: adjust depth · Right-click: remove")
                                        .build(window, cx)
                                })
                                .child(format!(
                                    "{}→{} {:+.0}%",
                                    mod_source_short(s.source),
                                    s.target.label(),
                                    s.amount * 100.0
                                ))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                        this.synth_ui.canvas_drag =
                                            Some(SynthCanvasDrag::ModDepth {
                                                slot,
                                                origin_y: e.position.y,
                                                start_amount: this.synth.params.voice.matrix[slot]
                                                    .amount,
                                            });
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |this, _, _, cx| {
                                        this.clear_matrix_slot(slot);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        })),
                )
            })
    }
}
