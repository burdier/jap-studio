//! Interactive Vital-style rotary knob with outer modulation rings, badges, and mod menu.
use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        knob::{KnobSpec, rotary_knob_with_mods},
    },
    synth::{SynthKnobDrag, format_synth_param_value},
    synth_mods::{
        KnobModMenu, MACRO_MOD_SOURCES, MOD_PALETTE_SOURCES, SynthCanvasDrag, SynthModDrag,
        mod_arcs_for_param, mod_source_color, mod_source_short, param_mod_target, slots_for_param,
    },
};
use elevate::devices::synth::{MATRIX_SLOTS, ModSource, ModTarget, param};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, ScrollEvent, div, prelude::*,
    px, rgb, rgba,
};

pub(super) struct VitalKnobConfig {
    pub param_id: u16,
    pub label: &'static str,
    pub hint: &'static str,
    pub min: f32,
    pub max: f32,
    pub default_val: f32,
    pub bipolar: bool,
    pub color: u32,
    pub diameter: f32,
    pub width: f32,
}

impl DawApp {
    pub(super) fn render_vital_knob(
        &self,
        cfg: VitalKnobConfig,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let param_id = cfg.param_id;
        let label = cfg.label;
        let min = cfg.min;
        let max = cfg.max;
        let default_val = cfg.default_val;
        let value = self.synth.params.get_param(param_id);
        let span = (max - min).max(1e-4);
        let fraction = ((value - min) / span).clamp(0.0, 1.0);
        let readout = format_synth_param_value(param_id, value);
        let target_opt = param_mod_target(param_id);
        let armed = self.synth_ui.armed_mod_source;
        let armed_match = target_opt.is_some() && armed.is_some();
        let mod_arcs = mod_arcs_for_param(&self.synth.params.voice.matrix, param_id, fraction, ds);
        let active_mods = slots_for_param(&self.synth.params.voice.matrix, param_id);
        let drop_accent = armed.map_or(ds.cyan, |s| mod_source_color(s, ds));

        let mut box_el = div()
            .id(("vital-knob", param_id as usize))
            .w(px(cfg.width))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(1.5))
            .py(px(3.))
            .px(px(2.))
            .rounded(px(ds.radius_sm))
            .when(armed_match, |el| {
                el.bg(rgba((drop_accent << 8) | 0x16))
                    .border_1()
                    .border_color(rgba((drop_accent << 8) | 0xaa))
                    .cursor_pointer()
            })
            .when(!armed_match, |el| {
                el.border_1()
                    .border_color(rgba(0x00000000))
                    .cursor(gpui::CursorStyle::ResizeUpDown)
            })
            .items_center()
            .child(
                div()
                    .w_full()
                    .text_center()
                    .truncate()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(ds.text))
                    .child(label),
            )
            .child(rotary_knob_with_mods(
                ds,
                KnobSpec {
                    fraction,
                    bipolar: cfg.bipolar,
                    color: cfg.color,
                    diameter: cfg.diameter,
                },
                &mod_arcs,
            ))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .font_family("monospace")
                    .text_size(px(9.))
                    .text_color(rgb(cfg.color))
                    .child(readout),
            );

        if active_mods.is_empty() {
            box_el = box_el.child(
                div()
                    .w_full()
                    .text_center()
                    .text_size(px(8.))
                    .text_color(rgb(ds.muted))
                    .truncate()
                    .child(cfg.hint),
            );
        } else {
            box_el = box_el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_center()
                    .gap(px(2.))
                    .children(active_mods.into_iter().take(2).map(|(slot, s)| {
                        let mc = mod_source_color(s.source, ds);
                        div()
                            .id(("vital-kmod", slot * 100 + param_id as usize))
                            .px(px(3.))
                            .rounded(px(2.))
                            .bg(rgba((mc << 8) | 0x26))
                            .border_1()
                            .border_color(rgba((mc << 8) | 0x88))
                            .text_size(px(7.5))
                            .font_family("monospace")
                            .text_color(rgb(mc))
                            .cursor(gpui::CursorStyle::ResizeUpDown)
                            .child(format!(
                                "{}{:+.0}",
                                mod_source_short(s.source),
                                s.amount * 100.0
                            ))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                    if event.click_count == 2 {
                                        this.clear_matrix_slot(slot);
                                    } else {
                                        this.synth_ui.canvas_drag =
                                            Some(SynthCanvasDrag::ModDepth {
                                                slot,
                                                origin_y: event.position.y,
                                                start_amount: this.synth.params.voice.matrix[slot]
                                                    .amount,
                                            });
                                    }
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
                            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                                let d = f32::from(event.delta.pixel_delta(px(20.)).y);
                                if d != 0.0 {
                                    let amt = if event.modifiers.shift { 0.02 } else { 0.08 };
                                    this.step_mod_slot_amount(slot, d.signum() * amt);
                                    cx.stop_propagation();
                                    cx.notify();
                                }
                            }))
                    })),
            );
        }

        if target_opt.is_some() {
            box_el = box_el
                .drag_over::<SynthModDrag>(move |s, _, _, _| {
                    s.border_color(rgb(drop_accent))
                        .bg(rgba((drop_accent << 8) | 0x2a))
                })
                .on_drop(cx.listener(move |this, drag: &SynthModDrag, _, cx| {
                    this.assign_mod_source(drag.source, param_id, 0.45);
                    this.synth_ui.armed_mod_source = None;
                    cx.stop_propagation();
                    cx.notify();
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _, _, cx| {
                        this.synth_ui.knob_mod_menu = Some(KnobModMenu {
                            param_id,
                            label,
                            default_val,
                        });
                        this.synth_ui.armed_mod_source = None;
                        cx.stop_propagation();
                        cx.notify();
                    }),
                );
        }

        box_el
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.synth_ui.knob_mod_menu = None;
                    if let Some(src) = this.synth_ui.armed_mod_source
                        && param_mod_target(param_id).is_some()
                    {
                        this.assign_mod_source(src, param_id, 0.45);
                        if !event.modifiers.shift {
                            this.synth_ui.armed_mod_source = None;
                        }
                    } else if event.click_count == 2 {
                        this.set_synth_voice_param(param_id, default_val);
                    } else {
                        let cur = this.synth.params.get_param(param_id);
                        this.synth_ui.knob_drag = Some(SynthKnobDrag {
                            param_id,
                            origin_y: event.position.y,
                            start_val: cur,
                            min,
                            max,
                        });
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                let delta = f32::from(event.delta.pixel_delta(px(20.)).y);
                if delta != 0.0 {
                    let step = if matches!(
                        param_id,
                        param::OSC_A_UNISON
                            | param::OSC_B_UNISON
                            | param::OSC_A_SEMI
                            | param::OSC_B_SEMI
                    ) {
                        1.0
                    } else if event.modifiers.shift {
                        span * 0.01
                    } else {
                        span * 0.04
                    };
                    let cur = this.synth.params.get_param(param_id);
                    let next = (cur + delta.signum() * step).clamp(min, max);
                    this.set_synth_voice_param(param_id, next);
                    this.status_message = format!(
                        "Hay Synth · {label}: {}",
                        format_synth_param_value(param_id, next)
                    );
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    pub(super) fn render_knob_mod_menu(
        &self,
        menu: KnobModMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let existing = slots_for_param(&self.synth.params.voice.matrix, menu.param_id);
        let free_slots = self
            .synth
            .params
            .voice
            .matrix
            .iter()
            .filter(|s| {
                s.source == ModSource::None || s.target == ModTarget::None || s.amount.abs() < 1e-4
            })
            .count();

        div()
            .id("vital-knob-mod-menu")
            .absolute()
            .top(px(72.))
            .right(px(20.))
            .w(px(300.))
            .p_3()
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.cyan))
            .flex()
            .flex_col()
            .gap_2()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.cyan))
                            .child(format!("MODULATE · {}", menu.label)),
                    )
                    .child(
                        pill_button(ds, "×", false, ds.muted)
                            .id("vital-kmod-menu-close")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.synth_ui.knob_mod_menu = None;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
            .when(!existing.is_empty(), |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .children(existing.into_iter().map(|(slot, s)| {
                            let c = mod_source_color(s.source, ds);
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .px_2()
                                .py(px(3.))
                                .rounded(px(3.))
                                .bg(rgb(ds.panel_dark))
                                .border_1()
                                .border_color(rgba((c << 8) | 0x77))
                                .child(
                                    div()
                                        .text_size(px(9.5))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(c))
                                        .child(format!(
                                            "{} ({:+.0}%)",
                                            s.source.label(),
                                            s.amount * 100.0
                                        )),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(3.))
                                        .child(
                                            pill_button(ds, "−", false, ds.muted)
                                                .id(("km-sub", slot))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.step_mod_slot_amount(slot, -0.10);
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }),
                                                ),
                                        )
                                        .child(
                                            pill_button(ds, "+", false, ds.cyan)
                                                .id(("km-add", slot))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.step_mod_slot_amount(slot, 0.10);
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }),
                                                ),
                                        )
                                        .child(
                                            pill_button(ds, "±", false, ds.accent)
                                                .id(("km-inv", slot))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.invert_mod_slot(slot);
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }),
                                                ),
                                        )
                                        .child(
                                            pill_button(ds, "×", false, ds.muted)
                                                .id(("km-del", slot))
                                                .on_mouse_down(
                                                    MouseButton::Left,
                                                    cx.listener(move |this, _, _, cx| {
                                                        this.clear_matrix_slot(slot);
                                                        cx.stop_propagation();
                                                        cx.notify();
                                                    }),
                                                ),
                                        ),
                                )
                        })),
                )
            })
            .child(
                div()
                    .text_size(px(9.))
                    .text_color(rgb(ds.muted))
                    .child(format!(
                        "Add modulation ({free_slots}/{MATRIX_SLOTS} slots free):"
                    )),
            )
            .child(
                div().flex().flex_wrap().gap_1().children(
                    MOD_PALETTE_SOURCES
                        .iter()
                        .chain(MACRO_MOD_SOURCES.iter())
                        .copied()
                        .enumerate()
                        .map(|(i, src)| {
                            let c = mod_source_color(src, ds);
                            pill_button(ds, mod_source_short(src), false, c)
                                .id(("km-src", i))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.assign_mod_source(src, menu.param_id, 0.45);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                ),
            )
            .child(
                div()
                    .pt_1()
                    .border_t_1()
                    .border_color(rgb(ds.border))
                    .flex()
                    .justify_between()
                    .child(
                        pill_button(ds, "Reset knob to default", false, ds.muted)
                            .id("km-reset-knob")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_synth_voice_param(menu.param_id, menu.default_val);
                                    this.synth_ui.knob_mod_menu = None;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
    }
}
