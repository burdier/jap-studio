//! Visual panel for Hey Convolver: wooden cabinet aesthetic + real stereo FFT engine.
use crate::ui::{
    DawApp,
    components::{
        button::flat_control,
        fx_knob::{FxKnobConfig, fx_knob},
        slider::{FractionSet, Reset},
    },
    explorer::ExplorerSampleDrag,
    fx::FxTarget,
};
use elevate::musical::{
    fx::{
        FxEdit, FxKind,
        cabinet::{
            CabinetImpulse, DECAY_PARAMETER, GAIN_PARAMETER, ID, MAX_IR_SECONDS, MIC_PARAMETER,
            MIC_POSITIONS, MIX_PARAMETER, MODELS, PREDELAY_PARAMETER, decay_value, gain_db_value,
            mic_index, mix_value, predelay_ms_value,
        },
    },
    track::TrackDevice,
};
use gpui::{AppContext, Context, ElementId, MouseButton, div, prelude::*, px, rgb, rgba};
use std::rc::Rc;

impl DawApp {
    pub(super) fn cabinet_panel(&self, cx: &mut Context<Self>) -> Option<gpui::Div> {
        let target = self.fx.current?;
        if self.active_fx_track_id() != Some(target.track) {
            return None;
        }
        self.cabinet_panel_for(target, cx)
    }

    pub(super) fn cabinet_panel_for(
        &self,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Div> {
        let id = target.node?;
        let node = self.fx_node(target)?;
        let FxKind::Effect {
            plugin_id: TrackDevice::Hay { catalog_id },
            parameters,
        } = &node.kind
        else {
            return None;
        };
        if catalog_id != ID {
            return None;
        }
        let model = (parameters.get(&0).copied().unwrap_or(0.) as usize).min(MODELS.len() - 1);
        let ds = &self.ds;
        let custom = node.cabinet_ir.as_ref();
        let mic = mic_index(parameters.get(&MIC_PARAMETER)).unwrap_or(1);
        let mix = mix_value(parameters.get(&MIX_PARAMETER), custom.is_some(), model);
        let gain_db = gain_db_value(parameters.get(&GAIN_PARAMETER));
        let predelay_ms = predelay_ms_value(parameters.get(&PREDELAY_PARAMETER));
        let decay = decay_value(parameters.get(&DECAY_PARAMETER));

        let switches = div()
            .flex()
            .flex_wrap()
            .gap_1()
            .children(MODELS.iter().enumerate().map(|(i, label)| {
                flat_control(ds, custom.is_none() && i == model, ds.accent)
                    .px_2()
                    .py(px(3.))
                    .text_xs()
                    .child(*label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) =
                                this.edit_fx(target.track, FxEdit::Cabinet(id, i as u8, None))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
            }));

        let select_mic = |i: usize| {
            cx.listener(move |this, _: &gpui::MouseDownEvent, _, cx| {
                if mic != i {
                    if let Err(e) =
                        this.edit_fx(target.track, FxEdit::Parameter(id, MIC_PARAMETER, i as f32))
                    {
                        this.status_message = e;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            })
        };

        let ring = |diameter: f32, color: u32| {
            div()
                .absolute()
                .left(px((76. - diameter) / 2.))
                .top(px((76. - diameter) / 2.))
                .size(px(diameter))
                .rounded_full()
                .border_1()
                .border_color(rgb(color))
        };

        let speaker = div()
            .relative()
            .flex_shrink_0()
            .size(px(76.))
            .rounded_full()
            .bg(rgb(ds.panel_dark))
            .child(ring(74., ds.muted))
            .child(ring(64., ds.border))
            .child(ring(56., ds.border))
            .child(ring(27., ds.muted))
            .children([38., 54., 70.].into_iter().enumerate().map(|(i, x)| {
                div()
                    .absolute()
                    .left(px(x - 8.))
                    .top(px(30.))
                    .size(px(16.))
                    .cursor_pointer()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .size(px(if i == mic { 10. } else { 5. }))
                            .rounded_full()
                            .bg(rgb(if i == mic { ds.cyan } else { ds.muted })),
                    )
                    .on_mouse_down(MouseButton::Left, select_mic(i))
            }));

        let body = div().flex().gap_2().items_center().child(speaker).child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(ds.muted))
                        .child(if custom.is_some() {
                            "IR Tone"
                        } else {
                            "Position / Tone"
                        }),
                )
                .child(div().flex().flex_wrap().gap_1().children(
                    MIC_POSITIONS.iter().enumerate().map(|(i, label)| {
                        flat_control(ds, i == mic, ds.cyan)
                            .px(px(5.))
                            .py(px(3.))
                            .text_xs()
                            .child(*label)
                            .on_mouse_down(MouseButton::Left, select_mic(i))
                    }),
                ))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(ds.muted))
                        .child(["Brighter", "Natural response", "Smooth highs"][mic]),
                ),
        );

        let set_param = move |param: u32, val: f32| {
            move |this: &mut DawApp, cx: &mut Context<DawApp>| {
                if let Err(e) = this.edit_fx(target.track, FxEdit::Parameter(id, param, val)) {
                    this.status_message = e;
                }
                cx.notify();
            }
        };

        let set_mix: FractionSet = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            set_param(MIX_PARAMETER, f.clamp(0.0, 1.0))(this, cx);
        }));
        let reset_mix: Reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            let def = if model == 3 { 1.0 } else { 0.35 };
            set_param(MIX_PARAMETER, def)(this, cx);
        }));
        let set_decay: FractionSet = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            set_param(DECAY_PARAMETER, 0.1 + f.clamp(0.0, 1.0) * 0.9)(this, cx);
        }));
        let reset_decay: Reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            set_param(DECAY_PARAMETER, 1.0)(this, cx);
        }));
        let set_pre: FractionSet = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            set_param(PREDELAY_PARAMETER, (f.clamp(0.0, 1.0) * 120.0).round())(this, cx);
        }));
        let reset_pre: Reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            set_param(PREDELAY_PARAMETER, 0.0)(this, cx);
        }));
        let set_out: FractionSet = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            let db = ((f.clamp(0.0, 1.0) * 24.0 - 12.0) * 2.0).round() / 2.0;
            set_param(GAIN_PARAMETER, db)(this, cx);
        }));
        let reset_out: Reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            set_param(GAIN_PARAMETER, 0.0)(this, cx);
        }));

        let knobs = div()
            .flex()
            .flex_wrap()
            .items_start()
            .gap(px(6.))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("cab-mix", id.0 as usize)),
                    label: "Mix".into(),
                    value_text: format!("{:.0}%", mix * 100.0),
                    fraction: mix,
                    bipolar: false,
                    color: ds.cyan,
                    width: 62.0,
                    diameter: 30.0,
                    map_armed: false,
                    mods: &[],
                },
                set_mix,
                reset_mix,
            ))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("cab-decay", id.0 as usize)),
                    label: "Decay".into(),
                    value_text: format!("{:.0}%", decay * 100.0),
                    fraction: (decay - 0.1) / 0.9,
                    bipolar: false,
                    color: ds.accent,
                    width: 62.0,
                    diameter: 30.0,
                    map_armed: false,
                    mods: &[],
                },
                set_decay,
                reset_decay,
            ))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("cab-predelay", id.0 as usize)),
                    label: "Pre-delay".into(),
                    value_text: format!("{:.0} ms", predelay_ms),
                    fraction: predelay_ms / 120.0,
                    bipolar: false,
                    color: ds.cyan,
                    width: 62.0,
                    diameter: 30.0,
                    map_armed: false,
                    mods: &[],
                },
                set_pre,
                reset_pre,
            ))
            .child(fx_knob(
                ds,
                FxKnobConfig {
                    id: ElementId::from(("cab-output", id.0 as usize)),
                    label: "Output".into(),
                    value_text: format!("{gain_db:+.1} dB"),
                    fraction: (gain_db + 12.0) / 24.0,
                    bipolar: true,
                    color: ds.accent,
                    width: 62.0,
                    diameter: 30.0,
                    map_armed: false,
                    mods: &[],
                },
                set_out,
                reset_out,
            ));

        let stain = crate::ui::design::blend_color(0xb08359, ds.orange, 18);
        let wood = crate::ui::design::blend_color(ds.panel, stain, 32);
        let grain = crate::ui::design::blend_color(wood, ds.text, 23);

        let ir_dropzone = div()
            .py(px(4.))
            .px_2()
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.panel_dark))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .text_xs()
            .child(if let Some(ir) = custom {
                div().text_color(rgb(ds.cyan)).truncate().child(format!(
                    "{} · {:.2} s · {:.1} kHz",
                    ir.name,
                    ir.duration_seconds(),
                    ir.rate as f64 / 1000.0
                ))
            } else {
                div()
                    .text_color(rgb(ds.muted))
                    .child(format!("Drop a WAV capture · max {MAX_IR_SECONDS} s"))
            })
            .when(custom.is_some(), |row| {
                row.child(
                    div()
                        .id("convolver-clear-ir")
                        .px(px(5.))
                        .rounded(px(3.))
                        .bg(rgba((ds.text << 8) | 0x15))
                        .hover(|b| b.bg(rgba((ds.danger << 8) | 0x35)))
                        .text_color(rgb(ds.text))
                        .cursor_pointer()
                        .child("×")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Err(e) = this
                                    .edit_fx(target.track, FxEdit::Cabinet(id, model as u8, None))
                                {
                                    this.status_message = e;
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .on_drop(cx.listener(move |this, drag: &ExplorerSampleDrag, _, cx| {
                this.load_cabinet_ir(target, drag.path.clone(), cx);
                cx.stop_propagation();
            }))
            .on_drop(
                cx.listener(move |this, paths: &gpui::ExternalPaths, _, cx| {
                    if let Some(path) = paths.paths().first() {
                        this.load_cabinet_ir(target, path.clone(), cx);
                    }
                    cx.stop_propagation();
                }),
            );

        let left_cab = div()
            .w(px(236.0))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(6.))
            .child(div().flex().items_center().gap_2().child(switches))
            .child(body);

        let right_controls = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(6.))
            .child(knobs)
            .child(ir_dropzone);

        Some(
            div()
                .relative()
                .overflow_hidden()
                .h_full()
                .p(px(8.))
                .flex()
                .flex_row()
                .items_stretch()
                .gap(px(10.))
                .bg(rgb(wood))
                .text_color(rgb(ds.text))
                .child(
                    gpui::svg()
                        .data(
                            include_bytes!("../../../assets/textures/cabinet-grain.svg").as_slice(),
                        )
                        .absolute()
                        .inset_0()
                        .size_full()
                        .text_color(rgb(grain)),
                )
                .child(left_cab)
                .child(right_controls),
        )
    }

    fn load_cabinet_ir(
        &mut self,
        target: FxTarget,
        path: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        let Some(id) = target.node else { return };
        let job = cx.background_spawn(async move {
            let file = crate::audio::AudioFile::decode(&path)?;
            if file.frames.len() > file.sample_rate as usize * MAX_IR_SECONDS {
                return Err(format!("IR exceeds {MAX_IR_SECONDS} seconds"));
            }
            let mut pcm = Vec::with_capacity(file.frames.len() * 4);
            for x in file.frames.iter().flatten() {
                pcm.extend_from_slice(&((x.clamp(-1., 1.) * 32767.).round() as i16).to_le_bytes());
            }
            CabinetImpulse::new(file.name, file.sample_rate, pcm)
        });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                if let Err(e) = result
                    .and_then(|ir| this.edit_fx(target.track, FxEdit::Cabinet(id, 0, Some(ir))))
                {
                    this.status_message = e;
                }
                cx.notify();
            });
        })
        .detach();
    }
}
