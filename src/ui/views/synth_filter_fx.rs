//! Vital-style Filter frequency response curve, Sub/Noise generator, and FX controls.
use super::synth_knob::VitalKnobConfig;
use crate::ui::{
    DawApp, components::button::pill_button, synth_curves::sample_filter_response,
    synth_mods::SynthCanvasDrag,
};
use elevate::devices::synth::{DistMode, FilterKind, param};
use gpui::{
    Bounds, Context, Corners, Div, Edges, FontWeight, MouseButton, MouseDownEvent, canvas,
    component::tooltip::Tooltip, div, fill, point, prelude::*, px, quad, rgb, rgba, size,
};

impl DawApp {
    pub(super) fn render_vital_filter_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let vp = &params.voice;
        let fkind = vp.filter_kind;
        let cutoff = params.tone;
        let res = vp.filter_res;
        let col = ds.accent;
        let cyan = ds.cyan;
        let bg_surf = ds.arrangement_surface();
        let grid_col = ds.border;
        let bg_node = ds.bg;

        let filter_canvas = div()
            .id("vital-filter-curve")
            .w_full()
            .h(px(62.))
            .rounded(px(ds.radius_sm))
            .bg(rgb(bg_surf))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .cursor(gpui::CursorStyle::Crosshair)
            .tooltip(|window, cx| {
                Tooltip::new("Drag horizontally: Cutoff · Vertically: Resonance").build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    this.synth_ui.canvas_drag = Some(SynthCanvasDrag::Filter {
                        origin_x: e.position.x,
                        origin_y: e.position.y,
                        start_cutoff: this.synth.params.tone,
                        start_res: this.synth.params.voice.filter_res,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let w = f32::from(bounds.size.width).max(1.0);
                        let h = f32::from(bounds.size.height).max(1.0);
                        let cols = 64usize;
                        let dx = w / cols as f32;
                        for step in 1..4 {
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(w * step as f32 * 0.25), bounds.top()),
                                    size(px(1.0), bounds.size.height),
                                ),
                                rgba((grid_col << 8) | 0x2c),
                            ));
                        }
                        let pad = 6.0;
                        let usable_h = (h - pad * 2.0).max(6.0);
                        for i in 0..cols {
                            let u = i as f32 / (cols - 1) as f32;
                            let mag = sample_filter_response(fkind, cutoff, res, u);
                            let y = pad + (1.0 - mag) * usable_h;
                            let prev = if i > 0 {
                                let pu = (i - 1) as f32 / (cols - 1) as f32;
                                pad + (1.0 - sample_filter_response(fkind, cutoff, res, pu))
                                    * usable_h
                            } else {
                                y
                            };
                            let fill_h = (h - y).max(1.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(i as f32 * dx), bounds.top() + px(y)),
                                    size(px(dx.max(1.2)), px(fill_h)),
                                ),
                                rgba((col << 8) | 0x28),
                            ));
                            let top = y.min(prev);
                            let seg_h = (y - prev).abs().max(2.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(top - 0.6),
                                    ),
                                    size(px((dx + 0.7).max(1.8)), px(seg_h)),
                                ),
                                rgb(col),
                            ));
                        }
                        let hx = (cutoff.clamp(0.02, 0.98) * w).clamp(4.0, w - 4.0);
                        let hy = pad
                            + (1.0 - sample_filter_response(fkind, cutoff, res, cutoff)) * usable_h;
                        window.paint_quad(quad(
                            Bounds::new(
                                point(bounds.left() + px(hx - 4.5), bounds.top() + px(hy - 4.5)),
                                size(px(9.0), px(9.0)),
                            ),
                            Corners::all(px(4.5)),
                            rgb(cyan),
                            Edges::all(px(1.2)),
                            rgb(bg_node),
                            gpui::BorderStyle::default(),
                        ));
                    },
                )
                .size_full(),
            );

        div()
            .flex_1()
            .min_w(px(230.))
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
                    .child(
                        div()
                            .text_size(px(10.5))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.accent))
                            .child("FILTER 1"),
                    )
                    .child(div().flex().flex_wrap().gap(px(3.)).children(
                        FilterKind::ALL.into_iter().map(|kind| {
                            pill_button(ds, kind.label(), fkind == kind, ds.accent)
                                .id(("vital-filter-kind", kind as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_voice_param(
                                            param::FILTER_KIND,
                                            kind as u8 as f32,
                                        );
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                    )),
            )
            .child(filter_canvas)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_1()
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::TONE,
                            label: "CUTOFF",
                            hint: "70–19k",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.55,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 25.,
                            width: 60.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::FILTER_RES,
                            label: "RES",
                            hint: "Q Peak",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.12,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 25.,
                            width: 60.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::FILTER_DRIVE,
                            label: "DRIVE",
                            hint: "Sat",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.cyan,
                            diameter: 25.,
                            width: 60.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::FILTER_KEYTRACK,
                            label: "KEYTRK",
                            hint: "Track",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.25,
                            bipolar: false,
                            color: ds.muted,
                            diameter: 25.,
                            width: 60.,
                        },
                        cx,
                    )),
            )
    }

    pub(super) fn render_vital_sub_noise_fx_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let vp = &self.synth.params.voice;
        div()
            .flex_1()
            .min_w(px(230.))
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
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                pill_button(
                                    ds,
                                    if vp.sub_octave == 0 {
                                        "SUB -1"
                                    } else {
                                        "SUB -2"
                                    },
                                    vp.sub_level > 0.01,
                                    ds.accent,
                                )
                                .id("vital-sub-oct")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        let next = if this.synth.params.voice.sub_octave == 0 {
                                            1.0
                                        } else {
                                            0.0
                                        };
                                        this.set_synth_voice_param(param::SUB_OCTAVE, next);
                                        if this.synth.params.voice.sub_level < 0.01 {
                                            this.set_synth_voice_param(param::SUB_LEVEL, 0.45);
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                pill_button(ds, "NOISE", vp.noise_level > 0.01, ds.cyan)
                                    .id("vital-noise-toggle")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            let next = if this.synth.params.voice.noise_level > 0.01
                                            {
                                                0.0
                                            } else {
                                                0.18
                                            };
                                            this.set_synth_voice_param(param::NOISE_LEVEL, next);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(3.))
                            .children(DistMode::ALL.into_iter().map(|mode| {
                                pill_button(
                                    ds,
                                    mode.label(),
                                    vp.dist_mode == mode && vp.dist_mix > 0.01,
                                    ds.accent,
                                )
                                .id(("vital-dist-mode", mode as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_voice_param(
                                            param::DIST_MODE,
                                            mode as u8 as f32,
                                        );
                                        if this.synth.params.voice.dist_mix < 0.05 {
                                            this.set_synth_voice_param(param::DIST_MIX, 0.40);
                                            this.set_synth_voice_param(param::DIST_DRIVE, 0.35);
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                            })),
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
                            param_id: param::SUB_LEVEL,
                            label: "SUB",
                            hint: "Bass",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::NOISE_LEVEL,
                            label: "NOISE",
                            hint: "Air",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.cyan,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::NOISE_COLOR,
                            label: "COLOR",
                            hint: "Tone",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.55,
                            bipolar: false,
                            color: ds.muted,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::GLIDE,
                            label: "GLIDE",
                            hint: "Porta",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.muted,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    )),
            )
            .child(
                div()
                    .pt_1()
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_1()
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::DIST_DRIVE,
                            label: "DIST",
                            hint: vp.dist_mode.label(),
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::DIST_MIX,
                            label: "D.MIX",
                            hint: "Wet",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.accent,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::CHORUS_MIX,
                            label: "CHORUS",
                            hint: "Width",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.0,
                            bipolar: false,
                            color: ds.cyan,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    ))
                    .child(self.render_vital_knob(
                        VitalKnobConfig {
                            param_id: param::GAIN,
                            label: "OUT",
                            hint: "Master",
                            min: 0.0,
                            max: 1.0,
                            default_val: 0.80,
                            bipolar: false,
                            color: ds.text,
                            diameter: 22.,
                            width: 58.,
                        },
                        cx,
                    )),
            )
    }
}
