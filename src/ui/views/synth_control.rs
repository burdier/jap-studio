//! Voice control faces share one gesture and modulation layer.
use crate::ui::{
    DawApp,
    components::{
        curve_overlay::{CurvePath, paint::paint_curve},
        fader::{Rail, Scale},
        knob::{self, KnobSpec},
        tree::TreeStyle,
    },
    synth_mods::mod_arcs_for_param,
};
use elevate::devices::synth::param;
use gpui::{Bounds, Context, Div, MouseButton, Pixels, canvas, div, prelude::*, px, rgb, rgba};
use std::{cell::Cell, rc::Rc};

pub(super) enum ControlFace {
    Dial { diameter: f32, bipolar: bool },
    Steps,
    Value,
    Rail(Rail),
    Wave(CurvePath),
}

pub(super) struct VoiceControl {
    pub param_id: u16,
    pub label: &'static str,
    pub min: f32,
    pub max: f32,
    pub default_val: f32,
    pub color: u32,
    pub width: f32,
    pub face: ControlFace,
}

impl VoiceControl {
    pub fn wave(id: u16, default: f32, color: u32, samples: &[f32; 96]) -> Self {
        let wave = CurvePath {
            points: samples
                .iter()
                .enumerate()
                .map(|(i, sample)| (i as f32 / (samples.len() - 1) as f32, 0.5 + sample * 0.45))
                .collect(),
            color,
            stroke_px: 1.8,
            fill_alpha: 42,
        };
        Self::new(id, "Frame", default, color, ControlFace::Wave(wave))
    }

    fn new(
        param_id: u16,
        label: &'static str,
        default_val: f32,
        color: u32,
        face: ControlFace,
    ) -> Self {
        Self {
            param_id,
            label,
            min: 0.,
            max: 1.,
            default_val,
            color,
            width: 70.,
            face,
        }
    }

    pub fn value(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self::new(id, label, default, color, ControlFace::Value)
    }

    pub fn steps(id: u16, label: &'static str, color: u32) -> Self {
        let voices = matches!(id, param::OSC_A_UNISON | param::OSC_B_UNISON);
        let (min, max, default) = if voices {
            (1., 7., 1.)
        } else {
            (-24., 24., 0.)
        };
        Self {
            min,
            max,
            width: 98.,
            ..Self::new(id, label, default, color, ControlFace::Steps)
        }
    }

    pub fn dial(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            width: 62.,
            ..Self::new(
                id,
                label,
                default,
                color,
                ControlFace::Dial {
                    diameter: 32.,
                    bipolar: false,
                },
            )
        }
    }

    pub fn macro_dial(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            width: 78.,
            ..Self::new(
                id,
                label,
                default,
                color,
                ControlFace::Dial {
                    diameter: 44.,
                    bipolar: false,
                },
            )
        }
    }

    pub fn slider(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            width: 100.,
            ..Self::new(
                id,
                label,
                default,
                color,
                ControlFace::Rail(Rail::Horizontal),
            )
        }
    }

    pub fn level(id: u16, label: &'static str, default: f32, color: u32) -> Self {
        Self {
            width: 56.,
            ..Self::new(id, label, default, color, ControlFace::Rail(Rail::Vertical))
        }
    }
}

impl DawApp {
    pub(super) fn voice_control_face(
        &self,
        control: VoiceControl,
        fraction: f32,
        readout: String,
        bounds: Rc<Cell<Bounds<Pixels>>>,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let VoiceControl {
            param_id,
            label,
            color,
            width,
            face,
            min,
            max,
            ..
        } = control;
        let frame = knob::frame(ds, width);
        let label_text = knob::label(ds, label);
        let value = knob::readout(ds, readout, color);
        match face {
            ControlFace::Dial { diameter, bipolar } => {
                let arcs =
                    mod_arcs_for_param(&self.synth.params.voice.matrix, param_id, fraction, ds);
                frame
                    .child(label_text)
                    .child(knob::rotary_knob_with_mods(
                        ds,
                        KnobSpec {
                            diameter,
                            color,
                            fraction,
                            bipolar,
                        },
                        &arcs,
                    ))
                    .child(value)
            }
            ControlFace::Value => frame
                .bg(rgb(ds.arrangement_surface()))
                .child(label_text)
                .child(value),
            ControlFace::Steps => {
                let step = |delta: f32, cx: &mut Context<Self>| {
                    let hover = ds.panel_hover;
                    div()
                        .w(px(20.))
                        .flex_shrink_0()
                        .text_center()
                        .text_size(px(13.))
                        .text_color(rgb(ds.text))
                        .rounded(px(3.))
                        .hover(move |s| s.bg(rgb(hover)))
                        .cursor_pointer()
                        .child(if delta < 0. { "−" } else { "+" })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if this.synth_ui.armed_mod_source.is_some() {
                                    return;
                                }
                                let next =
                                    (this.synth.params.get_param(param_id) + delta).clamp(min, max);
                                this.set_synth_voice_param(param_id, next);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                };
                frame
                    .bg(rgb(ds.arrangement_surface()))
                    .child(label_text)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .w_full()
                            .child(step(-1., cx))
                            .child(value.flex_1())
                            .child(step(1., cx)),
                    )
            }
            ControlFace::Rail(axis) => {
                let style = TreeStyle::from(ds);
                let rail = canvas(
                    move |rect, _, _| bounds.set(rect),
                    move |rect, (), window, _| {
                        axis.paint(rect, style, Scale::Linear, fraction, color, window)
                    },
                )
                .w_full()
                .flex_shrink_0();
                match axis {
                    Rail::Vertical => frame.child(label_text).child(rail.h(px(54.))).child(value),
                    Rail::Horizontal => frame
                        .cursor(gpui::CursorStyle::ResizeLeftRight)
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .items_center()
                                .child(label_text.flex_1())
                                .child(value.w(px(38.))),
                        )
                        .child(rail.h(px(14.))),
                }
            }
            ControlFace::Wave(wave) => {
                let grid = ds.border;
                frame
                    .flex_1()
                    .min_w(px(154.))
                    .bg(rgb(ds.arrangement_surface()))
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |rect, (), window, _| {
                                let mid = rect.top() + rect.size.height * 0.5;
                                window.paint_quad(gpui::fill(
                                    Bounds::new(
                                        gpui::point(rect.left(), mid),
                                        gpui::size(rect.size.width, px(1.)),
                                    ),
                                    rgba((grid << 8) | 0x88),
                                ));
                                paint_curve(rect, &wave, 0.5, window);
                            },
                        )
                        .w_full()
                        .h(px(63.)),
                    )
                    .child(
                        div()
                            .flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(label_text.w(px(52.)))
                            .child(
                                div()
                                    .flex_1()
                                    .h(px(3.))
                                    .rounded(px(2.))
                                    .bg(rgb(ds.border))
                                    .child(
                                        div().h_full().w(gpui::relative(fraction)).bg(rgb(color)),
                                    ),
                            )
                            .child(value.w(px(50.))),
                    )
            }
        }
    }
}
