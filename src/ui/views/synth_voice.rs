//! Vital-inspired main VOICE screen: OSC 1, OSC 2, Filter, and Mod Rack.
use super::synth_knob::VitalKnobConfig;
use crate::ui::{
    DawApp,
    components::button::pill_button,
    synth_curves::sample_wavetable_preview,
    synth_mods::{SynthCanvasDrag, mod_source_color},
};
use elevate::devices::synth::{SynthEngineKind, WarpMode, WavetableKind, param};
use gpui::{
    Bounds, Context, Div, FontWeight, IntoElement, MouseButton, MouseDownEvent, canvas,
    component::tooltip::Tooltip, div, fill, point, prelude::*, px, rgb, rgba, size,
};

impl DawApp {
    pub(super) fn render_synth_voice_tab(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let active_notes = self.synth.active_note_count();
        let armed = self.synth_ui.armed_mod_source;

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .when_some(armed, |root, source| {
                let c = mod_source_color(source, ds);
                root.child(
                    div()
                        .px_3()
                        .py(px(5.))
                        .rounded(px(ds.radius_sm))
                        .bg(rgba((c << 8) | 0x22))
                        .border_1()
                        .border_color(rgb(c))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(c))
                                .child(format!(
                                    "⊕ Mapping {} → click any highlighted knob (Hold Shift: multi-map · Esc: cancel)",
                                    source.label()
                                )),
                        )
                        .child(
                            pill_button(ds, "Done", true, c)
                                .id("vital-mod-arm-done")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.synth_ui.armed_mod_source = None;
                                        this.status_message = "Mod mapping finished".into();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(470.))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(self.render_vital_osc1_card(cx))
                            .child(self.render_vital_osc2_card(cx))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(self.render_vital_filter_card(cx))
                                    .child(self.render_vital_sub_noise_fx_card(cx)),
                            ),
                    )
                    .child(self.render_vital_mod_rack(active_notes, cx)),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn render_osc_wave_canvas(
        &self,
        id: &'static str,
        osc: usize,
        wave: [f32; 96],
        color: u32,
        fill_alpha: u32,
        height: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let bg_surf = ds.arrangement_surface();
        let grid_col = ds.border;
        div()
            .id(id)
            .w(px(122.))
            .h(px(height))
            .flex_shrink_0()
            .rounded(px(ds.radius_sm))
            .bg(rgb(bg_surf))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .cursor(gpui::CursorStyle::ResizeUpDown)
            .tooltip(|window, cx| {
                Tooltip::new("Drag vertically to scan Wavetable Frame").build(window, cx)
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let start_frame = if osc == 0 {
                        this.synth.params.shape
                    } else {
                        this.synth.params.voice.osc_b_pos
                    };
                    this.synth_ui.canvas_drag = Some(SynthCanvasDrag::Wave {
                        osc,
                        origin_y: e.position.y,
                        start_frame,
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
                        let mid = h * 0.5;
                        window.paint_quad(fill(
                            Bounds::new(
                                point(bounds.left(), bounds.top() + px(mid)),
                                size(bounds.size.width, px(1.0)),
                            ),
                            rgba((grid_col << 8) | 0x45),
                        ));
                        let n = wave.len();
                        let dx = w / n as f32;
                        for i in 0..n {
                            let y = mid - wave[i] * (mid - 7.0);
                            let prev = if i > 0 {
                                mid - wave[i - 1] * (mid - 7.0)
                            } else {
                                y
                            };
                            let fill_t = y.min(mid);
                            let fill_h = (y - mid).abs().max(1.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(fill_t),
                                    ),
                                    size(px(dx.max(1.2)), px(fill_h)),
                                ),
                                rgba((color << 8) | fill_alpha),
                            ));
                            let top = y.min(prev);
                            let seg_h = (y - prev).abs().max(2.0);
                            window.paint_quad(fill(
                                Bounds::new(
                                    point(
                                        bounds.left() + px(i as f32 * dx),
                                        bounds.top() + px(top - 0.6),
                                    ),
                                    size(px((dx + 0.7).max(1.7)), px(seg_h)),
                                ),
                                rgb(color),
                            ));
                        }
                    },
                )
                .size_full(),
            )
    }

    fn render_vital_osc1_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let vp = &params.voice;
        let wt_label = params
            .custom_wt_a
            .as_ref()
            .map(|w| format!("★ {}", w.name))
            .unwrap_or_else(|| vp.osc_a_table.label().to_owned());
        let mut wave = [0.0_f32; 96];
        sample_wavetable_preview(
            vp.osc_a_table,
            params.custom_wt_a.as_deref(),
            params.shape,
            vp.osc_a_warp_mode,
            vp.osc_a_warp,
            &mut wave,
        );
        let wave_box =
            self.render_osc_wave_canvas("vital-osc1-wave", 0, wave, ds.cyan, 0x28, 74., cx);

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
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().w(px(7.)).h(px(7.)).rounded(px(4.)).bg(rgb(ds.cyan)))
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ds.text))
                                    .child("OSC 1"),
                            )
                            .child(div().w(px(142.)).child(self.step_selector(
                                "vital-osc1-table",
                                &wt_label,
                                ds.cyan,
                                cx,
                                |this, delta| {
                                    let cur = this.synth.params.voice.osc_a_table as u8 as isize;
                                    let next =
                                        (cur + delta).rem_euclid(WavetableKind::ALL.len() as isize);
                                    this.set_synth_voice_param(param::OSC_A_TABLE, next as f32);
                                },
                            )))
                            .child(div().w(px(104.)).child(self.step_selector(
                                "vital-osc1-warp",
                                vp.osc_a_warp_mode.label(),
                                ds.accent,
                                cx,
                                |this, delta| {
                                    let cur =
                                        this.synth.params.voice.osc_a_warp_mode as u8 as isize;
                                    let next =
                                        (cur + delta).rem_euclid(WarpMode::ALL.len() as isize);
                                    this.set_synth_voice_param(param::OSC_A_WARP_MODE, next as f32);
                                },
                            ))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(3.))
                            .children(SynthEngineKind::ALL.into_iter().map(|engine| {
                                pill_button(
                                    ds,
                                    engine.label(),
                                    params.engine == engine,
                                    if engine == SynthEngineKind::Wavetable {
                                        ds.cyan
                                    } else {
                                        ds.accent
                                    },
                                )
                                .id(("vital-engine", engine as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_engine(engine);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                            })),
                    ),
            )
            .child(
                div().flex().items_center().gap_2().child(wave_box).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_LEVEL,
                                label: "LEVEL",
                                hint: "Amp A",
                                min: 0.0,
                                max: 1.0,
                                default_val: 1.0,
                                bipolar: false,
                                color: ds.text,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::SHAPE,
                                label: "FRAME",
                                hint: "WT Pos",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.45,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_WARP,
                                label: "WARP",
                                hint: vp.osc_a_warp_mode.label(),
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.0,
                                bipolar: false,
                                color: ds.accent,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_UNISON,
                                label: "UNISON",
                                hint: "Voices",
                                min: 1.0,
                                max: 7.0,
                                default_val: 1.0,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_DETUNE,
                                label: "DETUNE",
                                hint: "Cents",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.22,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_SPREAD,
                                label: "SPREAD",
                                hint: "Width",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.70,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_A_SEMI,
                                label: "PITCH",
                                hint: "±24 st",
                                min: -24.0,
                                max: 24.0,
                                default_val: 0.0,
                                bipolar: true,
                                color: ds.muted,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        )),
                ),
            )
    }

    fn render_vital_osc2_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let params = &self.synth.params;
        let vp = &params.voice;
        let active = vp.osc_b_level > 0.01
            || matches!(vp.osc_a_warp_mode, WarpMode::FmFromB | WarpMode::RingMod);
        let wt_label = params
            .custom_wt_b
            .as_ref()
            .map(|w| format!("★ {}", w.name))
            .unwrap_or_else(|| vp.osc_b_table.label().to_owned());
        let mut wave = [0.0_f32; 96];
        sample_wavetable_preview(
            vp.osc_b_table,
            params.custom_wt_b.as_deref(),
            vp.osc_b_pos,
            WarpMode::Off,
            0.0,
            &mut wave,
        );
        let wave_col = if active { ds.accent } else { ds.muted };
        let fill_alpha = if active { 0x26 } else { 0x12 };
        let wave_box =
            self.render_osc_wave_canvas("vital-osc2-wave", 1, wave, wave_col, fill_alpha, 68., cx);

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
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("vital-osc2-power")
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            let next = if this.synth.params.voice.osc_b_level > 0.01
                                            {
                                                0.0
                                            } else {
                                                0.50
                                            };
                                            this.set_synth_voice_param(param::OSC_B_LEVEL, next);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .child(div().w(px(7.)).h(px(7.)).rounded(px(4.)).bg(rgb(
                                        if vp.osc_b_level > 0.01 {
                                            ds.accent
                                        } else {
                                            ds.muted
                                        },
                                    )))
                                    .child(
                                        div()
                                            .text_size(px(10.5))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(rgb(if active {
                                                ds.text
                                            } else {
                                                ds.muted
                                            }))
                                            .child("OSC 2"),
                                    ),
                            )
                            .child(div().w(px(142.)).child(self.step_selector(
                                "vital-osc2-table",
                                &wt_label,
                                ds.accent,
                                cx,
                                |this, delta| {
                                    let cur = this.synth.params.voice.osc_b_table as u8 as isize;
                                    let next =
                                        (cur + delta).rem_euclid(WavetableKind::ALL.len() as isize);
                                    this.set_synth_voice_param(param::OSC_B_TABLE, next as f32);
                                },
                            ))),
                    )
                    .child(
                        pill_button(
                            ds,
                            "FM B→A",
                            vp.osc_a_warp_mode == WarpMode::FmFromB,
                            ds.accent,
                        )
                        .id("vital-osc2-fm-shortcut")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                let is_fm =
                                    this.synth.params.voice.osc_a_warp_mode == WarpMode::FmFromB;
                                let next_mode = if is_fm {
                                    WarpMode::Off
                                } else {
                                    WarpMode::FmFromB
                                };
                                this.set_synth_voice_param(
                                    param::OSC_A_WARP_MODE,
                                    next_mode as u8 as f32,
                                );
                                if !is_fm && this.synth.params.voice.osc_a_warp < 0.05 {
                                    this.set_synth_voice_param(param::OSC_A_WARP, 0.35);
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    ),
            )
            .child(
                div().flex().items_center().gap_2().child(wave_box).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_wrap()
                        .gap_1()
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_LEVEL,
                                label: "LEVEL",
                                hint: "0=FM",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.0,
                                bipolar: false,
                                color: ds.accent,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_POS,
                                label: "FRAME",
                                hint: "WT Pos",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.35,
                                bipolar: false,
                                color: ds.accent,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_SEMI,
                                label: "SEMI",
                                hint: "±24 st",
                                min: -24.0,
                                max: 24.0,
                                default_val: 0.0,
                                bipolar: true,
                                color: ds.muted,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_FINE,
                                label: "FINE",
                                hint: "±50 ct",
                                min: -1.0,
                                max: 1.0,
                                default_val: 0.0,
                                bipolar: true,
                                color: ds.muted,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_UNISON,
                                label: "UNISON",
                                hint: "Voices",
                                min: 1.0,
                                max: 7.0,
                                default_val: 1.0,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        ))
                        .child(self.render_vital_knob(
                            VitalKnobConfig {
                                param_id: param::OSC_B_DETUNE,
                                label: "DETUNE",
                                hint: "Cents",
                                min: 0.0,
                                max: 1.0,
                                default_val: 0.18,
                                bipolar: false,
                                color: ds.cyan,
                                diameter: 25.,
                                width: 64.,
                            },
                            cx,
                        )),
                ),
            )
    }
}
