//! Individual voice-card controls inside the same enclosure as the main panel.
use super::*;
use crate::ui::components::button::pill_button;
use rc::variation as var;

impl DawApp {
    pub(in crate::ui) fn render_lab_variation(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = LabPatch::from_params(&self.synth.params);
        let split = p.independent();
        let stable = split
            && [var::PITCH_SPREAD, var::PITCH_DRIFT, var::PHASE]
                .iter()
                .all(|&id| p.variation_amount(id) == 0.);
        let mut toolbar = div().flex().items_center().gap(px(5.)).h(px(36.)).child(
            div()
                .font_weight(FontWeight::BOLD)
                .mr(px(9.))
                .child("VOICE VARIATION"),
        );
        for (i, (label, active)) in [
            ("Vintage", !split),
            ("Split", split),
            ("Stable sub", stable),
        ]
        .into_iter()
        .enumerate()
        {
            toolbar = toolbar.child(
                pill_button(
                    &self.ds,
                    label,
                    active,
                    if i == 2 { self.ds.orange } else { self.ds.cyan },
                )
                .id(("lab-variation", i))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        this.set_lab_variation(i != 0, i == 2);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            );
        }
        toolbar = toolbar.child(
            div()
                .ml(px(10.))
                .text_size(px(12.))
                .text_color(rgb(0x665747))
                .child(if stable {
                    "Pitch variation off  ·  Drop and bend still work"
                } else if split {
                    "Independent controls  ·  Vintage recalls the linked sound"
                } else {
                    "Linked to Vintage  ·  Choose Split to edit each control"
                }),
        );
        let mut row = div().flex().w_full().items_start().mt(px(9.));
        if !split {
            row = row.child(
                div()
                    .w(px(108.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(div().font_weight(FontWeight::BOLD).child("ALL VOICES"))
                    .child(div().flex().mt(px(7.)).child(
                        self.lab440_dial(Dial(rc::VINTAGE, "Vintage", percent(p.vintage)), cx),
                    )),
            );
        }
        for (title, range, note) in [
            (
                "OSCILLATORS",
                0..3,
                "Spread per voice · Drift over time · Phase at attack",
            ),
            ("FILTER", 3..5, "Spread per voice · Drift while held"),
            ("ENVELOPE & AMP", 5..7, "Timing and level per voice"),
        ] {
            let mut dials = div().w_full().flex().mt(px(7.)).justify_around();
            for &(id, label) in &var::CONTROLS[range.clone()] {
                let value = p.variation_amount(id);
                if split {
                    dials = dials.child(self.lab440_dial(Dial(id, label, percent(value)), cx));
                } else {
                    // Preview the macro's actual amounts, never stale split values.
                    dials = dials.child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .opacity(0.62)
                            .child(panel_dial(&self.ds, id, value))
                            .child(div().text_size(px(11.)).line_height(px(14.)).child(label))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .line_height(px(13.))
                                    .child(percent(value)),
                            ),
                    );
                }
            }
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .flex_grow(range.len() as f32)
                    .flex_basis(px(0.))
                    .min_w(px(112. * range.len() as f32))
                    .when(!split || range.start != 0, |el| {
                        el.border_l_1().border_color(rgb(0xbdb6a8))
                    })
                    .child(div().font_weight(FontWeight::BOLD).child(title))
                    .child(dials)
                    .child(
                        div()
                            .mt(px(9.))
                            .text_size(px(11.))
                            .text_color(rgb(0x665747))
                            .child(note),
                    ),
            );
        }
        self.lab_case(
            div()
                .w_full()
                .px(px(20.))
                .text_size(px(13.))
                .child(toolbar)
                .child(row),
            1010.,
        )
    }
}
