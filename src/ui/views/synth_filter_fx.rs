//! Vital-style Filter frequency response curve, Sub/Noise generator, and FX controls.
use super::synth_knob::VitalKnobConfig;
use crate::ui::{
    DawApp, components::button::pill_button, synth_curves::sample_filter_response,
    synth_mods::SynthCanvasDrag,
};
use elevate::devices::synth::{DistMode, FilterKind, param};
use gpui::{
    Context, Div, FontWeight, MouseButton, component::tooltip::Tooltip, div, prelude::*, px, rgb,
};

impl DawApp {
    pub(super) fn render_vital_filter_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let vp = &params.voice;
        let fkind = vp.filter_kind;
        let cutoff = params.tone;
        let res = vp.filter_res;
        use crate::ui::components::{
            curve_overlay::{
                CurveAnchor, CurveGesture, CurveModel, CurvePath, interactive_curve_surface,
            },
            frequency,
        };
        let color = ds.focus_ink();

        let x = frequency::x(crate::ui::synth_curves::synth_cutoff_hz(cutoff));
        let response = |u| sample_filter_response(fkind, cutoff, res, u);
        let model = CurveModel {
            curves: vec![CurvePath {
                points: (0..=128)
                    .map(|i| {
                        let u = i as f32 / 128.;
                        (u, response(u))
                    })
                    .collect(),
                color,
                stroke_px: 2.,
                fill_alpha: 24,
            }],
            anchors: vec![CurveAnchor {
                x,
                y: res,
                color,
                stem: false,
                crosshair: false,
            }],
            ..frequency::response()
        };
        const DEFAULT_TONE: f32 = 0.55;
        const DEFAULT_RES: f32 = 0.12;
        let edit = std::rc::Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    this.synth_ui.canvas_drag = Some(SynthCanvasDrag::Filter);
                    let hz = frequency::hz(x);
                    let tone = crate::ui::synth_curves::synth_tone(hz);
                    this.set_synth_voice_param(param::TONE, tone);
                    this.set_synth_voice_param(param::FILTER_RES, y);
                    this.status_message = format!(
                        "Filter · {:.0} Hz · Res {:.0}%",
                        crate::ui::synth_curves::synth_cutoff_hz(tone),
                        y * 100.
                    );
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let current = this.synth.params.voice.filter_res;
                    let next = (current + delta * crate::ui::components::knob::wheel_step(fine))
                        .clamp(0., 1.);
                    this.set_synth_voice_param(param::FILTER_RES, next);
                }
                CurveGesture::Reset => {
                    this.set_synth_voice_param(param::TONE, DEFAULT_TONE);
                    this.set_synth_voice_param(param::FILTER_RES, DEFAULT_RES);
                }
                CurveGesture::Commit => {
                    this.synth_ui.canvas_drag = None;
                }
            }
            cx.notify();
        }));
        let filter_canvas =
            interactive_curve_surface("vital-filter-curve".into(), ds, model, 62., edit)
                .id("vital-filter-curve")
                .rounded(px(ds.radius_sm))
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgb(ds.border))
                .overflow_hidden()
                .tooltip(|window, cx| {
                    Tooltip::new(
                "Drag cutoff and resonance · Wheel resonance · Shift fine · Double-click reset",
            )
            .build(window, cx)
                });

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
                            crate::ui::components::button::choice_button(
                                ds,
                                kind.label(),
                                fkind == kind,
                                ds.accent,
                            )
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
                            hint: "70–17.5k",
                            min: 0.0,
                            max: 1.0,
                            default_val: DEFAULT_TONE,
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
                            default_val: DEFAULT_RES,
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
