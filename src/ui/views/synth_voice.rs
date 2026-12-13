//! Vital-inspired main VOICE screen: OSC 1, OSC 2, Filter, and Mod Rack.
use super::synth_control::{ControlFace, VoiceControl};
use crate::ui::{
    DawApp, components::button::pill_button, synth_curves::sample_wavetable_preview,
    synth_mods::mod_source_color,
};
use elevate::devices::synth::{SynthEngineKind, WarpMode, WavetableKind, param};
use gpui::{Context, Div, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb, rgba};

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
                                    "⊕ Mapping {} → click a highlighted control (Hold Shift: multi-map · Esc: cancel)",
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
                            .min_w(px(330.))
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

        div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(7.))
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
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(self.render_voice_control(
                        VoiceControl::new(
                            param::SHAPE,
                            "Frame",
                            0.45,
                            ds.cyan,
                            ControlFace::Wave(Box::new(wave)),
                        ),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.render_voice_control(
                                VoiceControl::steps(param::OSC_A_SEMI, "Pitch", ds.text),
                                cx,
                            ))
                            .child(self.render_voice_control(
                                VoiceControl::steps(param::OSC_A_UNISON, "Unison", ds.cyan),
                                cx,
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.render_voice_control(
                                VoiceControl::slider(
                                    param::OSC_A_WARP,
                                    "Warp",
                                    0.,
                                    if vp.osc_a_warp_mode == WarpMode::Off {
                                        ds.muted
                                    } else {
                                        ds.accent
                                    },
                                ),
                                cx,
                            ))
                            .child(self.render_voice_control(
                                VoiceControl::slider(
                                    param::OSC_A_SPREAD,
                                    "Spread",
                                    0.70,
                                    if vp.osc_a_unison > 1 {
                                        ds.cyan
                                    } else {
                                        ds.muted
                                    },
                                ),
                                cx,
                            )),
                    )
                    .child(self.render_voice_control(
                        VoiceControl::dial(
                            param::OSC_A_DETUNE,
                            "Detune",
                            0.22,
                            if vp.osc_a_unison > 1 {
                                ds.cyan
                            } else {
                                ds.muted
                            },
                        ),
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::level(param::OSC_A_LEVEL, "Level", 1., ds.cyan),
                        cx,
                    )),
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

        div()
            .flex()
            .flex_col()
            .gap_1()
            .p(px(7.))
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
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(self.render_voice_control(
                        VoiceControl::new(
                            param::OSC_B_POS,
                            "Frame",
                            0.35,
                            wave_col,
                            ControlFace::Wave(Box::new(wave)),
                        ),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(self.render_voice_control(
                                VoiceControl::steps(param::OSC_B_SEMI, "Pitch", ds.text),
                                cx,
                            ))
                            .child(self.render_voice_control(
                                VoiceControl::steps(param::OSC_B_UNISON, "Unison", ds.cyan),
                                cx,
                            )),
                    )
                    .child(self.render_voice_control(
                        VoiceControl {
                            min: -1.,
                            width: 100.,
                            ..VoiceControl::value(param::OSC_B_FINE, "Fine", 0., ds.text)
                        },
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::dial(
                            param::OSC_B_DETUNE,
                            "Detune",
                            0.18,
                            if vp.osc_b_unison > 1 {
                                ds.cyan
                            } else {
                                ds.muted
                            },
                        ),
                        cx,
                    ))
                    .child(self.render_voice_control(
                        VoiceControl::level(param::OSC_B_LEVEL, "Level", 0., ds.accent),
                        cx,
                    )),
            )
    }
}
