//! Interactive Vital-style ADSR envelope editor card (ENV 1 / ENV 2 / ENV 3).
use super::synth_knob::VitalKnobConfig;
use crate::ui::{
    DawApp,
    components::button::pill_button,
    synth_curves::sample_adsr_curve,
    synth_mods::{EnvDragZone, SynthCanvasDrag, mod_source_color},
};
use elevate::devices::synth::{EnvelopeMode, ModSource, param};
use gpui::{
    Bounds, Context, Corners, Div, Edges, MouseButton, MouseDownEvent, canvas, div, fill, point,
    prelude::*, px, quad, rgb, rgba, size,
};

impl DawApp {
    pub(super) fn render_vital_envelopes_card(
        &self,
        active_notes: usize,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let vp = &params.voice;
        let env_idx = self.synth_ui.selected_env.min(2);
        let env_source = match env_idx {
            0 => ModSource::Env1,
            1 => ModSource::Env2,
            _ => ModSource::Env3,
        };

        let (a_val, d_val, s_val, r_val, display_a, display_d, display_s, display_r) = match env_idx
        {
            0 => {
                if vp.env1_override {
                    (
                        vp.env1_attack,
                        vp.env1_decay,
                        vp.env1_sustain,
                        vp.env1_release,
                        vp.env1_attack,
                        vp.env1_decay,
                        vp.env1_sustain,
                        vp.env1_release,
                    )
                } else {
                    let t = params.time;
                    let (a, d, s, r) = match params.mode {
                        EnvelopeMode::Hit => {
                            (0.01, (0.15 + t * 0.7).min(1.0), 0.0, 0.12 + t * 0.25)
                        }
                        EnvelopeMode::Hold => {
                            (0.02 + t * 0.08, 0.25 + t * 0.35, 0.76, 0.15 + t * 0.4)
                        }
                        EnvelopeMode::Swell => {
                            (0.28 + t * 0.45, 0.35 + t * 0.3, 0.85, 0.35 + t * 0.45)
                        }
                    };
                    (
                        vp.env1_attack,
                        vp.env1_decay,
                        vp.env1_sustain,
                        vp.env1_release,
                        a,
                        d,
                        s,
                        r,
                    )
                }
            }
            1 => (
                vp.env2_attack,
                vp.env2_decay,
                vp.env2_sustain,
                vp.env2_release,
                vp.env2_attack,
                vp.env2_decay,
                vp.env2_sustain,
                vp.env2_release,
            ),
            _ => (
                0.01,
                vp.env3_decay,
                0.0,
                0.05,
                0.01,
                vp.env3_decay,
                0.0,
                0.05,
            ),
        };
        let _ = (a_val, d_val, s_val, r_val);

        let color = mod_source_color(env_source, ds);
        let bg_col = ds.arrangement_surface();
        let grid_col = ds.border;
        let accent_col = ds.accent;
        let bg_node = ds.bg;
        let play_u = if active_notes > 0 && env_idx == 0 {
            let dt = self
                .synth_ui
                .note_started_at
                .map_or(0.0, |t| t.elapsed().as_secs_f32());
            let atk_s = 0.015 + display_a * display_a * 2.0;
            if dt < atk_s {
                Some((dt / atk_s).clamp(0.0, 1.0) * (0.04 + display_a * 0.28))
            } else {
                let d_start = 0.04 + display_a * 0.28;
                let d_end = d_start + 0.08 + display_d * 0.28;
                let dec_s = 0.04 + display_d * display_d * 2.5;
                let f = ((dt - atk_s) / dec_s).clamp(0.0, 1.0);
                Some((d_start + f * (d_end - d_start)).min(0.74))
            }
        } else {
            None
        };

        let bounds_cell = self.synth_ui.env_bounds.clone();
        let env_canvas = div()
            .id("vital-env-canvas")
            .w_full()
            .h(px(100.))
            .rounded(px(ds.radius_sm))
            .bg(rgb(bg_col))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .cursor(gpui::CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let env = this.synth_ui.selected_env.min(2);
                    let u = this.synth_ui.env_bounds.get().map_or(0.5, |b| {
                        (f32::from(event.position.x - b.left()) / f32::from(b.size.width).max(1.0))
                            .clamp(0.0, 1.0)
                    });
                    let vp = &this.synth.params.voice;
                    let (sa, sd, ss, sr) = match env {
                        0 => (
                            vp.env1_attack,
                            vp.env1_decay,
                            vp.env1_sustain,
                            vp.env1_release,
                        ),
                        1 => (
                            vp.env2_attack,
                            vp.env2_decay,
                            vp.env2_sustain,
                            vp.env2_release,
                        ),
                        _ => (0.0, vp.env3_decay, 0.0, 0.0),
                    };
                    let zone = if u < 0.30 {
                        EnvDragZone::Attack
                    } else if u <= 0.72 {
                        EnvDragZone::DecaySustain
                    } else {
                        EnvDragZone::Release
                    };
                    this.synth_ui.canvas_drag = Some(SynthCanvasDrag::Env {
                        env,
                        zone,
                        origin_x: event.position.x,
                        origin_y: event.position.y,
                        start_a: sa,
                        start_d: sd,
                        start_s: ss,
                        start_r: sr,
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(
                    move |bounds, _, _| {
                        bounds_cell.set(Some(bounds));
                    },
                    move |bounds, (), window, _| {
                        let w = f32::from(bounds.size.width).max(1.0);
                        let h = f32::from(bounds.size.height).max(1.0);
                        for step in 1..4 {
                            let f = step as f32 * 0.25;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(w * f), bounds.top()),
                                    size(px(1.0), bounds.size.height),
                                ),
                                rgba((grid_col << 8) | 0x30),
                            ));
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left(), bounds.top() + px(h * f)),
                                    size(bounds.size.width, px(1.0)),
                                ),
                                rgba((grid_col << 8) | 0x30),
                            ));
                        }
                        let pad = 6.0;
                        let usable_h = (h - pad * 2.0).max(8.0);
                        let cols = 72usize;
                        let dx = w / cols as f32;
                        for i in 0..cols {
                            let u = i as f32 / (cols - 1) as f32;
                            let val =
                                sample_adsr_curve(display_a, display_d, display_s, display_r, u);
                            let y = pad + (1.0 - val) * usable_h;
                            let prev = if i > 0 {
                                let pu = (i - 1) as f32 / (cols - 1) as f32;
                                pad + (1.0
                                    - sample_adsr_curve(
                                        display_a, display_d, display_s, display_r, pu,
                                    ))
                                    * usable_h
                            } else {
                                y
                            };
                            let fill_h = (h - y).max(1.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(i as f32 * dx), bounds.top() + px(y)),
                                    size(px(dx.max(1.3)), px(fill_h)),
                                ),
                                rgba((color << 8) | 0x2a),
                            ));
                            let top = y.min(prev);
                            let seg_h = (y - prev).abs().max(2.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(top - 0.6),
                                    ),
                                    size(px((dx + 0.8).max(1.8)), px(seg_h)),
                                ),
                                rgb(color),
                            ));
                        }
                        let a_end = (0.04 + display_a.clamp(0.0, 1.0) * 0.28).clamp(0.04, 0.32);
                        let d_end = (a_end + 0.08 + display_d.clamp(0.0, 1.0) * 0.28)
                            .clamp(a_end + 0.08, 0.66);
                        let r_start =
                            (0.86 - display_r.clamp(0.0, 1.0) * 0.14).clamp(d_end + 0.04, 0.92);
                        for (nu, nv) in [(a_end, 1.0), (d_end, display_s), (r_start, display_s)] {
                            let nx = (nu * w).clamp(4.0, w - 4.0);
                            let ny = pad + (1.0 - nv) * usable_h;
                            window.paint_quad(quad(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(nx - 4.0),
                                        bounds.top() + px(ny - 4.0),
                                    ),
                                    size(px(8.0), px(8.0)),
                                ),
                                Corners::all(px(4.0)),
                                rgb(color),
                                Edges::all(px(1.2)),
                                rgb(bg_node),
                                gpui::BorderStyle::default(),
                            ));
                        }
                        if let Some(pu) = play_u {
                            let val =
                                sample_adsr_curve(display_a, display_d, display_s, display_r, pu);
                            let px_x = (pu * w).clamp(3.0, w - 3.0);
                            let py_y = pad + (1.0 - val) * usable_h;
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(bounds.left() + px(px_x), bounds.top() + px(2.0)),
                                    size(px(1.5), px(h - 4.0)),
                                ),
                                rgba((accent_col << 8) | 0x99),
                            ));
                            window.paint_quad(quad(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(px_x - 4.5),
                                        bounds.top() + px(py_y - 4.5),
                                    ),
                                    size(px(9.0), px(9.0)),
                                ),
                                Corners::all(px(4.5)),
                                rgb(accent_col),
                                Edges::all(px(1.2)),
                                rgb(bg_node),
                                gpui::BorderStyle::default(),
                            ));
                        }
                    },
                )
                .size_full(),
            );

        let knobs = match env_idx {
            0 => div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap_1()
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV1_ATTACK,
                        label: "ATK",
                        hint: "Env 1",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.02,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV1_DECAY,
                        label: "DEC",
                        hint: "Env 1",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.35,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV1_SUSTAIN,
                        label: "SUS",
                        hint: "Level",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.75,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV1_RELEASE,
                        label: "REL",
                        hint: "Tail",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.30,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                )),
            1 => div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap_1()
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV2_ATTACK,
                        label: "ATK",
                        hint: "Mod Env",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.01,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV2_DECAY,
                        label: "DEC",
                        hint: "Mod Env",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.32,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV2_SUSTAIN,
                        label: "SUS",
                        hint: "Mod Env",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.0,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                ))
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV2_RELEASE,
                        label: "REL",
                        hint: "Mod Env",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.25,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 68.,
                    },
                    cx,
                )),
            _ => div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(self.render_vital_knob(
                    VitalKnobConfig {
                        param_id: param::ENV3_DECAY,
                        label: "PUNCH",
                        hint: "Transient",
                        min: 0.0,
                        max: 1.0,
                        default_val: 0.12,
                        bipolar: false,
                        color,
                        diameter: 24.,
                        width: 72.,
                    },
                    cx,
                ))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            pill_button(ds, "+ Env3 → Pitch", false, ds.accent)
                                .id("env3-quick-pitch")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.assign_mod_source(
                                            ModSource::Env3,
                                            param::OSC_A_SEMI,
                                            0.35,
                                        );
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            pill_button(ds, "+ Env3 → Cutoff", false, color)
                                .id("env3-quick-cutoff")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.assign_mod_source(ModSource::Env3, param::TONE, 0.45);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                ),
        };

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
                        [(0, "ENV 1"), (1, "ENV 2"), (2, "ENV 3")].into_iter().map(
                            |(idx, title)| {
                                let active = env_idx == idx;
                                pill_button(ds, title, active, color)
                                    .id(("vital-env-tab", idx))
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.synth_ui.selected_env = idx;
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                            },
                        ),
                    ))
                    .child(self.render_mod_source_handle(
                        match env_idx {
                            0 => "env1-drag-handle",
                            1 => "env2-drag-handle",
                            _ => "env3-drag-handle",
                        },
                        env_source,
                        match env_idx {
                            0 => "MAP ENV1",
                            1 => "MAP ENV2",
                            _ => "MAP ENV3",
                        },
                        cx,
                    )),
            )
            .when(env_idx == 0, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(div().text_size(px(9.)).text_color(rgb(ds.muted)).child(
                            if vp.env1_override {
                                "Mode: Custom ADSR (active)"
                            } else {
                                "Quick Shape · drag curve/knobs for Custom ADSR"
                            },
                        ))
                        .child(
                            div()
                                .flex()
                                .gap_1()
                                .child(
                                    pill_button(ds, "ADSR", vp.env1_override, color)
                                        .id("vital-env1-custom")
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(|this, _, _, cx| {
                                                let next = if this.synth.params.voice.env1_override
                                                {
                                                    0.0
                                                } else {
                                                    1.0
                                                };
                                                this.set_synth_voice_param(
                                                    param::ENV1_OVERRIDE,
                                                    next,
                                                );
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        ),
                                )
                                .children(EnvelopeMode::ALL.into_iter().map(|mode| {
                                    let active = !vp.env1_override && params.mode == mode;
                                    pill_button(ds, mode.label(), active, ds.accent)
                                        .id(("vital-env1-mode", mode as usize))
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                this.set_synth_mode(mode);
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        )
                                })),
                        ),
                )
            })
            .child(env_canvas)
            .child(knobs)
    }
}
