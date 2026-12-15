//! Pad & FX tab inside the right-hand MPC Visual Editor:
//! Playback/Loop modes, Choke, rotary `fx_knob` dials, Filter, and quick FX presets.
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{choice_button, choice_control, toggle_badge},
        fx_knob::{FxKnobConfig, fx_knob},
    },
    pattern_editor::PatternAction,
};
use elevate::{
    devices::{
        filter::FilterMode,
        sampler::{
            ATTACK, CUTOFF, DrumPadMode, GAIN, LOOP_XFADE, PARAMS, PITCH_ENV, PadFxPreset, RELEASE,
            RESONANCE, TUNE,
        },
    },
    musical::{drums::DrumPiece, model::InstrumentId},
};
use gpui::{
    Context, Div, ElementId, FontWeight, MouseButton, component::tooltip::Tooltip, div, prelude::*,
    px, rgb,
};
use std::rc::Rc;

#[derive(Clone, Copy)]
enum KnobScale {
    Linear,
    LogHz,
    CubicMs,
}

fn to_fraction(param: usize, value: f32, scale: KnobScale) -> f32 {
    let spec = PARAMS[param];
    match scale {
        KnobScale::Linear => ((value - spec.min) / (spec.max - spec.min).max(1e-6)).clamp(0.0, 1.0),
        KnobScale::LogHz => {
            let lo = spec.min.max(1.0);
            let hi = spec.max.max(lo + 1.0);
            ((value.clamp(lo, hi) / lo).ln() / (hi / lo).ln()).clamp(0.0, 1.0)
        }
        KnobScale::CubicMs => {
            let norm = ((value - spec.min) / (spec.max - spec.min).max(1e-6)).clamp(0.0, 1.0);
            norm.cbrt()
        }
    }
}

fn from_fraction(param: usize, frac: f32, scale: KnobScale) -> f32 {
    let spec = PARAMS[param];
    let f = frac.clamp(0.0, 1.0);
    match scale {
        KnobScale::Linear => spec.min + (spec.max - spec.min) * f,
        KnobScale::LogHz => {
            let lo = spec.min.max(1.0);
            let hi = spec.max.max(lo + 1.0);
            lo * (hi / lo).powf(f)
        }
        KnobScale::CubicMs => spec.min + (spec.max - spec.min) * f.powi(3),
    }
}

fn format_param(param: usize, value: f32) -> String {
    match param {
        TUNE | PITCH_ENV => format!("{value:+.1} st"),
        CUTOFF => {
            if value >= 1000.0 {
                format!("{:.1} kHz", value / 1000.0)
            } else {
                format!("{value:.0} Hz")
            }
        }
        RESONANCE => format!("{value:.1} dB"),
        GAIN => format!("{value:+.1} dB"),
        ATTACK | RELEASE => {
            if value >= 1000.0 {
                format!("{:.2} s", value / 1000.0)
            } else {
                format!("{value:.0} ms")
            }
        }
        LOOP_XFADE => format!("{value:.1}%"),
        _ => format!("{value:.0}"),
    }
}

fn card(ds: &DesignSystem) -> Div {
    div()
        .w_full()
        .p(px(8.0))
        .rounded(px(5.0))
        .bg(rgb(ds.panel))
        .border_1()
        .border_color(rgb(ds.frame_border()))
}

impl DawApp {
    pub(super) fn render_pad_fx_tab(&self, piece: &DrumPiece, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let id = piece.id;
        let s = &piece.sampler;
        let mode = s.pad_mode();
        let loop_active = matches!(mode, DrumPadMode::LoopFwd | DrumPadMode::LoopPingPong);

        // Row 1: Playback Mode + Rev + Cut + Choke Group + Apply All
        let mut mode_row = div().flex().items_center().flex_wrap().gap(px(4.0));
        for (idx, m) in DrumPadMode::ALL.into_iter().enumerate() {
            let active = mode == m;
            let color = match m {
                DrumPadMode::LoopFwd | DrumPadMode::LoopPingPong => ds.cyan,
                _ => ds.accent,
            };
            mode_row = mode_row.child(
                choice_button(ds, m.label(), active, color)
                    .id(("mpc-ed-mode", idx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::SetPadMode {
                                piece: id,
                                mode: m,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        let tip_apply_all = self.tr("mpc.sculpt_apply_all_tooltip");
        let choke_lbl = piece
            .choke_group
            .map_or_else(|| "Choke Off".to_string(), |g| format!("Choke G{g}"));
        mode_row = mode_row
            .child(
                toggle_badge(ds, self.tr("mpc.rev"), s.reverse, ds.orange)
                    .id("mpc-ed-rev")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::ToggleReverse(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                toggle_badge(ds, self.tr("mpc.cut"), s.choke, ds.warning)
                    .id("mpc-ed-cut")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::RetriggerChoke(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                choice_button(ds, choke_lbl, piece.choke_group.is_some(), ds.warning)
                    .id("mpc-ed-choke")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Choke {
                                piece: id,
                                delta: 1,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Choke {
                                piece: id,
                                delta: -1,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                choice_control(ds, false, ds.cyan)
                    .id("mpc-ed-apply-all")
                    .h(px(20.0))
                    .px(px(6.0))
                    .text_size(px(9.0))
                    .child(self.tr("mpc.sculpt_apply_all"))
                    .tooltip(move |window, cx| Tooltip::new(tip_apply_all).build(window, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::ApplyChopSettingsToKit(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );

        // Row 2: Native FX Knobs (Tune, Drop, Cutoff, Res, Gain, Atk, Rel + Loop XFade)
        let mut knobs_row = div()
            .flex()
            .items_start()
            .flex_wrap()
            .gap(px(6.0))
            .child(self.render_mpc_knob(
                id,
                TUNE,
                "Tune",
                s.get(TUNE),
                KnobScale::Linear,
                true,
                ds.accent,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                PITCH_ENV,
                "Drop",
                s.get(PITCH_ENV),
                KnobScale::Linear,
                true,
                ds.orange,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                CUTOFF,
                "Cutoff",
                s.get(CUTOFF),
                KnobScale::LogHz,
                false,
                ds.cyan,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                RESONANCE,
                "Res",
                s.get(RESONANCE),
                KnobScale::Linear,
                false,
                ds.cyan,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                GAIN,
                "Gain",
                s.get(GAIN),
                KnobScale::Linear,
                true,
                ds.success,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                ATTACK,
                "Atk",
                s.get(ATTACK),
                KnobScale::CubicMs,
                false,
                ds.warning,
                cx,
            ))
            .child(self.render_mpc_knob(
                id,
                RELEASE,
                "Rel",
                s.get(RELEASE),
                KnobScale::CubicMs,
                false,
                ds.warning,
                cx,
            ));

        if loop_active {
            knobs_row = knobs_row.child(self.render_mpc_knob(
                id,
                LOOP_XFADE,
                "XFade",
                s.get(LOOP_XFADE),
                KnobScale::Linear,
                false,
                ds.cyan,
                cx,
            ));
        }

        // Row 3: Filter toggle/mode + Quick FX Presets
        let flt_lbl = match s.filter_mode {
            FilterMode::LowPass => "LP",
            FilterMode::HighPass => "HP",
            FilterMode::BandPass => "BP",
        };
        let mut fx_row = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.0))
            .child(
                toggle_badge(ds, format!("Flt {flt_lbl}"), s.filter, ds.cyan)
                    .id("mpc-ed-flt")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::Filter(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::CycleFilterMode(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(div().w(px(4.0)))
            .child(
                div()
                    .text_size(px(9.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .child("FX"),
            );

        for (idx, preset) in PadFxPreset::ALL.into_iter().enumerate() {
            fx_row = fx_row.child(
                choice_control(ds, false, ds.accent)
                    .id(("mpc-ed-fx", idx))
                    .h(px(20.0))
                    .px(px(6.0))
                    .text_size(px(9.5))
                    .child(preset.label())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_pattern_action(PatternAction::ApplyPadFx {
                                piece: id,
                                preset,
                            });
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(card(ds).child(mode_row))
            .child(card(ds).child(knobs_row))
            .child(card(ds).child(fx_row))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_mpc_knob(
        &self,
        id: InstrumentId,
        param: usize,
        label: &'static str,
        value: f32,
        scale: KnobScale,
        bipolar: bool,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let default_val = PARAMS[param].default;
        let on_set = Rc::new(cx.listener(move |this, &frac: &f32, _, cx| {
            let val = from_fraction(param, frac, scale);
            this.apply_pattern_action(PatternAction::SampleParam {
                piece: id,
                param,
                value: val,
            });
            cx.notify();
        }));
        let on_reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            this.apply_pattern_action(PatternAction::SampleParam {
                piece: id,
                param,
                value: default_val,
            });
            cx.notify();
        }));

        div().child(fx_knob(
            ds,
            FxKnobConfig {
                id: ElementId::from(("mpc-knob", (id.0 as usize) * 32 + param)),
                label: label.into(),
                value_text: format_param(param, value),
                fraction: to_fraction(param, value, scale),
                bipolar,
                color,
                width: 58.0,
                diameter: 30.0,
                map_armed: false,
                mods: &[],
            },
            on_set,
            on_reset,
        ))
    }
}
