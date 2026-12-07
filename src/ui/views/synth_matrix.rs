//! Mod Matrix tab: famous sound/effect preset browser + 12 routing slots.
use crate::ui::{
    DawApp,
    components::{
        button::pill_button,
        knob::{KnobSpec, rotary_knob},
    },
    synth::SynthKnobDrag,
    synth_matrix_presets::{MATRIX_PRESETS, MatrixPresetCategory},
    synth_mods::mod_source_color,
};
use elevate::devices::synth::{MATRIX_SLOTS, ModSource, ModTarget, param};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, ScrollEvent,
    component::tooltip::Tooltip, div, prelude::*, px, rgb, rgba,
};

impl DawApp {
    pub(super) fn render_synth_matrix_tab(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let matrix = &self.synth.params.voice.matrix;
        let active_cat = self.synth_ui.matrix_category;
        let routes_only = self.synth_ui.matrix_routes_only;
        let active_preset = self.synth_ui.active_matrix_preset;

        let filtered: Vec<_> = MATRIX_PRESETS
            .iter()
            .enumerate()
            .filter(|(_, p)| active_cat == MatrixPresetCategory::All || p.category == active_cat)
            .collect();

        let preset_browser = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .p(px(8.))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgb(ds.border))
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
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(rgb(ds.accent))
                                    .child("MOD MATRIX · FAMOUS FX & SOUND PRESETS (12 SLOTS)"),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .text_color(rgb(ds.muted))
                                    .child(if routes_only {
                                        "Routes Only: applies the 12 Matrix slots without changing your current LFO/ENV/Filter knobs"
                                    } else {
                                        "Auto-Shape Mods: applies routes + shapes LFO/ENV/Filter/FX (keeps your OSC wavetables)"
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .child(
                                pill_button(
                                    ds,
                                    if routes_only {
                                        "Mode: Routes Only"
                                    } else {
                                        "Mode: + Shape Mods"
                                    },
                                    !routes_only,
                                    ds.cyan,
                                )
                                .id("matrix-mode-toggle")
                                .tooltip(|window, cx| {
                                    Tooltip::new(
                                        "Toggle whether applying a preset also shapes LFO/ENV/Filter/FX or strictly sets Matrix slots 1–12",
                                    )
                                    .build(window, cx)
                                })
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.synth_ui.matrix_routes_only =
                                            !this.synth_ui.matrix_routes_only;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                            )
                            .child(
                                pill_button(ds, "Clear All", false, ds.muted)
                                    .id("matrix-clear-all")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| {
                                            this.clear_all_matrix_slots();
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.))
                    .children(MatrixPresetCategory::ALL.into_iter().enumerate().map(
                        |(idx, cat)| {
                            let selected = active_cat == cat;
                            pill_button(ds, cat.label(), selected, ds.accent)
                                .id(("matrix-cat", idx))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.synth_ui.matrix_category = cat;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        },
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(5.))
                    .children(filtered.into_iter().map(|(idx, preset)| {
                        let is_active = active_preset == Some(preset.id);
                        let color = if matches!(
                            preset.category,
                            MatrixPresetCategory::Bass | MatrixPresetCategory::RhythmGate
                        ) {
                            ds.cyan
                        } else {
                            ds.accent
                        };
                        let tooltip_txt: gpui::SharedString = format!(
                            "{} ({} routes) — {}",
                            preset.name,
                            preset.slots.len(),
                            preset.description
                        )
                        .into();
                        let pid = preset.id;
                        div()
                            .id(("matrix-preset", idx))
                            .px(px(8.))
                            .py(px(4.))
                            .rounded(px(ds.radius_sm))
                            .bg(if is_active {
                                rgba((color << 8) | 0x2a)
                            } else {
                                rgb(ds.bg)
                            })
                            .border_1()
                            .border_color(rgb(if is_active { color } else { ds.border }))
                            .hover(|s| s.border_color(rgb(color)).bg(rgba((color << 8) | 0x18)))
                            .cursor_pointer()
                            .flex()
                            .items_center()
                            .gap(px(5.))
                            .tooltip(move |window, cx| {
                                Tooltip::new(tooltip_txt.clone()).build(window, cx)
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.apply_matrix_preset(pid);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                            .child(
                                div()
                                    .text_size(px(9.5))
                                    .font_weight(if is_active {
                                        FontWeight::BOLD
                                    } else {
                                        FontWeight::MEDIUM
                                    })
                                    .text_color(rgb(if is_active { color } else { ds.text }))
                                    .child(preset.name),
                            )
                            .child(
                                div()
                                    .px(px(4.))
                                    .py(px(1.))
                                    .rounded(px(3.))
                                    .bg(rgba((color << 8) | 0x1e))
                                    .font_family("monospace")
                                    .text_size(px(8.))
                                    .text_color(rgb(color))
                                    .child(format!("{} · {}r", preset.badge, preset.slots.len())),
                            )
                    })),
            );

        let render_row = |slot: usize, cx: &mut Context<Self>| {
            let entry = matrix[slot];
            let active = entry.source != ModSource::None
                && entry.target != ModTarget::None
                && entry.amount.abs() > 0.005;
            let amt_pid = param::matrix_amount(slot);
            let amt_frac = (entry.amount + 1.0) * 0.5;
            let src_color = if entry.source != ModSource::None {
                mod_source_color(entry.source, ds)
            } else {
                ds.muted
            };
            div()
                .id(("matrix-row", slot))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_2()
                .py(px(5.))
                .rounded(px(ds.radius_sm))
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgb(if active { ds.cyan } else { ds.border }))
                .child(
                    div()
                        .w(px(20.))
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if active { ds.cyan } else { ds.muted }))
                        .child(format!("#{}", slot + 1)),
                )
                .child(div().flex_1().min_w(px(120.)).child(self.step_selector(
                    match slot {
                        0 => "mx-s0",
                        1 => "mx-s1",
                        2 => "mx-s2",
                        3 => "mx-s3",
                        4 => "mx-s4",
                        5 => "mx-s5",
                        6 => "mx-s6",
                        7 => "mx-s7",
                        8 => "mx-s8",
                        9 => "mx-s9",
                        10 => "mx-s10",
                        _ => "mx-s11",
                    },
                    entry.source.label(),
                    src_color,
                    cx,
                    move |this, delta| this.step_matrix_source(slot, delta),
                )))
                .child(
                    div()
                        .id(("matrix-amt", slot))
                        .w(px(84.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .gap_1()
                        .cursor(gpui::CursorStyle::ResizeUpDown)
                        .child(rotary_knob(
                            ds,
                            KnobSpec {
                                fraction: amt_frac,
                                bipolar: true,
                                color: if active { ds.cyan } else { ds.muted },
                                diameter: 22.,
                            },
                        ))
                        .child(
                            div()
                                .w(px(44.))
                                .flex_shrink_0()
                                .font_family("monospace")
                                .text_right()
                                .text_size(px(10.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(if active { ds.cyan } else { ds.muted }))
                                .child(format!("{:+.0}%", entry.amount * 100.0)),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                if event.click_count == 2 {
                                    this.set_synth_voice_param(amt_pid, 0.0);
                                } else {
                                    this.synth_ui.knob_drag = Some(SynthKnobDrag {
                                        param_id: amt_pid,
                                        origin_y: event.position.y,
                                        start_val: this.synth.params.get_param(amt_pid),
                                        min: -1.0,
                                        max: 1.0,
                                    });
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                            let delta = f32::from(event.delta.pixel_delta(px(20.)).y);
                            if delta != 0.0 {
                                let step = if event.modifiers.shift { 0.02 } else { 0.06 };
                                let cur = this.synth.params.get_param(amt_pid);
                                this.set_synth_voice_param(amt_pid, cur + delta.signum() * step);
                                cx.stop_propagation();
                                cx.notify();
                            }
                        })),
                )
                .child(div().text_color(rgb(ds.muted)).child("→"))
                .child(div().flex_1().min_w(px(130.)).child(self.step_selector(
                    match slot {
                        0 => "mx-t0",
                        1 => "mx-t1",
                        2 => "mx-t2",
                        3 => "mx-t3",
                        4 => "mx-t4",
                        5 => "mx-t5",
                        6 => "mx-t6",
                        7 => "mx-t7",
                        8 => "mx-t8",
                        9 => "mx-t9",
                        10 => "mx-t10",
                        _ => "mx-t11",
                    },
                    entry.target.label(),
                    if entry.target != ModTarget::None {
                        ds.cyan
                    } else {
                        ds.muted
                    },
                    cx,
                    move |this, delta| this.step_matrix_target(slot, delta),
                )))
                .child(
                    pill_button(ds, "×", false, ds.muted)
                        .id(("matrix-clear", slot))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.clear_matrix_slot(slot);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
        };

        let left_col = div()
            .flex_1()
            .min_w(px(410.))
            .flex()
            .flex_col()
            .gap_1()
            .children((0..MATRIX_SLOTS / 2).map(|i| render_row(i, cx)));
        let right_col = div()
            .flex_1()
            .min_w(px(410.))
            .flex()
            .flex_col()
            .gap_1()
            .children((MATRIX_SLOTS / 2..MATRIX_SLOTS).map(|i| render_row(i, cx)));

        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .child(preset_browser)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(left_col)
                    .child(right_col),
            )
    }
}
