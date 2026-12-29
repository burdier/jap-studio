//! Lab 440 — timing board and probes for the per-voice modulator.
use super::synth_control::VoiceControl;
use crate::ui::{
    DawApp,
    components::{
        button::choice_button,
        curve_overlay::{
            CurvePath,
            paint::{paint_curve, paint_grid},
        },
    },
};
use elevate::devices::lab440::{
    self as lab, LabPatch,
    graph::{Input, Node},
    lfo::{self, Timing},
};
use gpui::{Context, Div, FontWeight, IntoElement, MouseButton, canvas, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn lab_lfo_scope(&self, p: &LabPatch, mini: bool) -> Div {
        let ds = &self.ds;
        let t = Timing::new(p.lfo_trim, 0);
        let seconds = 2. / t.hz(p.lfo_rate);
        let live = self.lab_trace(seconds);
        let active = live.is_some();
        let (wave, span) = live.unwrap_or_else(|| {
            let count = if mini { 192 } else { 640 };
            (
                (0..=count)
                    .map(|i| {
                        t.preview(
                            p.lfo_rate,
                            p.lfo_shape,
                            (i as f64 * 2. / count as f64).fract(),
                        )
                    })
                    .collect(),
                seconds,
            )
        });
        let cyan = ds.cyan;
        let amber = ds.orange;
        let border = ds.border;
        let trace = |j: usize, color, stroke_px, fill_alpha| CurvePath {
            points: wave
                .iter()
                .enumerate()
                .map(|(i, s)| (i as f32 / (wave.len() - 1) as f32, 0.5 + s[j] * 0.27))
                .collect(),
            color,
            stroke_px,
            fill_alpha,
        };
        let cap = trace(0, amber, 1.4, 0);
        let cv = trace(1, cyan, 1.9, 22);
        let (hi, lo) = (0.5 + t.upper as f32 * 0.27, 0.5 + t.lower as f32 * 0.27);
        let tag = if active { "LIVE" } else { "PREVIEW" };
        let duration = if span < 1. {
            format!("{:.0} ms", span * 1000.)
        } else {
            format!("{span:.2} s")
        };
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(5.))
            .px(px(9.))
            .py(px(7.))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(border))
            .rounded(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(10.))
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(if active { ds.success } else { ds.muted }))
                            .child(tag),
                    )
                    .when(!mini, |el| {
                        el.child(div().text_color(rgb(amber)).child("C1 · volts"))
                            .child(div().text_color(rgb(cyan)).child("CV · output"))
                    })
                    .child(div().text_color(rgb(ds.muted)).child(duration)),
            )
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        paint_grid(
                            bounds,
                            &[0., 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.],
                            &[0., 0.25, 0.5, 0.75, 1.],
                            border,
                            window,
                        );
                        paint_grid(bounds, &[], &[hi, lo], amber, window);
                        paint_curve(bounds, &cap, 0.5, window);
                        paint_curve(bounds, &cv, 0.5, window);
                    },
                )
                .w_full()
                .h(px(if mini { 62. } else { 158. })),
            )
    }
    fn lab_lfo_bank(
        &self,
        title: &'static str,
        knobs: [(u16, &'static str); 5],
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(5.))
            .p(px(8.))
            .bg(rgb(ds.panel_dark))
            .rounded(px(4.))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(10.))
                    .text_color(rgb(ds.muted))
                    .child(title),
            )
            .child(
                div()
                    .flex()
                    .justify_between()
                    .children(knobs.into_iter().map(|(id, label)| {
                        let color = if matches!(id, lab::LFO_RATE | lab::LFO_SHAPE | lfo::SKEW) {
                            ds.cyan
                        } else {
                            ds.orange
                        };
                        let mut dial = VoiceControl::dial(id, label, lab::default_value(id), color);
                        dial.width = 86.;
                        self.render_voice_control(dial, cx)
                    })),
            )
    }
    pub(in crate::ui) fn render_lab_lfo(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = LabPatch::from_params(&self.synth.params);
        let t = Timing::new(p.lfo_trim, 0);
        let amount = p.graph.amount(Node::Lfo, Input::Cutoff);
        let routed = p.graph.iter().any(|w| w.from == Node::Lfo);
        let comparing = self.synth_ui.lab_preview.stock_lfo();
        let panel = div()
            .flex()
            .flex_col()
            .min_w_0()
            .flex_1()
            .gap(px(7.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_color(rgb(ds.cyan))
                            .font_weight(FontWeight::BOLD)
                            .child("LFO   /   RC + SCHMITT"),
                    )
                    .child(div().child(format!(
                        "Base {:.3} Hz   ·   Rise {:.1}%   /   Fall {:.1}%",
                        t.hz(p.lfo_rate),
                        t.duty() * 100.,
                        100. - t.duty() * 100.
                    ))),
            )
            .child(self.lab_lfo_scope(&p, false))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .items_center()
                    .child(
                        choice_button(
                            ds,
                            if amount == 0. {
                                "Patch → Cutoff".to_owned()
                            } else {
                                format!("Unplug Cutoff  {:+.0}%", amount * 100.)
                            },
                            amount != 0.,
                            ds.cyan,
                        )
                        .id("lfo-cutoff-toggle")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.lfo_cutoff_cable();
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(div().text_color(rgb(ds.muted)).child(if !routed {
                        "Unpatched · Connect a cable to hear it."
                    } else if p.graph.connected(Input::Rate) {
                        "Rate CV connected · Live speed can vary."
                    } else {
                        "Hold a note to trace the signal."
                    })),
            );
        let board=div().w(px(490.)).flex_shrink_0().flex().flex_col().gap(px(7.))
            .child(div().flex().items_center().justify_between()
                .child(div().font_weight(FontWeight::BOLD).child("COMPONENTS"))
                .child(choice_button(ds,if comparing{"Restore components"}else{"Compare stock"},comparing,ds.orange)
                    .id("lfo-compare").on_mouse_down(MouseButton::Left,cx.listener(|this,_,_,cx|{
                        this.compare_lfo_components();cx.stop_propagation();cx.notify();
                    }))))
            .child(self.lab_lfo_bank("01    TIMING     /     Rate → R1 → C1 → comparator",[(lab::LFO_RATE,"Rate"),(lfo::R,"R1"),(lfo::C,"C1"),(lfo::SKEW,"Rise share"),(lab::LFO_SHAPE,"Shape")],cx))
            .child(self.lab_lfo_bank("02    SWITCHING & TOLERANCES",[(lfo::HIGH,"Upper trip"),(lfo::LOW,"Lower trip"),(lfo::EDGE,"Edge"),(lfo::SPREAD_RC,"C1 spread"),(lfo::TEMP,"Temp")],cx))
            .child(div().text_size(px(10.)).text_color(rgb(ds.muted)).child("Spread per voice · R1 up to ±1%, C1 up to ±5%. Rate is calibrated at 100 kΩ / 1 µF."));
        div()
            .id("lab-lfo-board")
            .w_full()
            .overflow_x_scroll()
            .flex_shrink_0()
            .child(
                div()
                    .w_full()
                    .min_w(px(940.))
                    .flex()
                    .p(px(11.))
                    .gap(px(16.))
                    .text_size(px(11.))
                    .text_color(rgb(ds.text))
                    .child(panel)
                    .child(board),
            )
    }
}
