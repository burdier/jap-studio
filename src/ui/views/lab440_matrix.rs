//! Matrix and Cables are two editors for the same modulation routes.
use crate::ui::{
    DawApp,
    components::{button::choice_button, slider::slider_bar, tree::TreeStyle},
};
use elevate::devices::lab440::{
    LabPatch,
    graph::{Input, Node},
    matrix::{COLORS, GROUPS},
};
use gpui::{Context, ElementId, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};
use std::rc::Rc;
const ROWS: [Node; 19] = [
    Node::Lfo,
    Node::ModEnv,
    Node::Pulse,
    Node::Env,
    Node::FilterEnv,
    Node::Velocity,
    Node::Pressure,
    Node::Slide,
    Node::Wheel,
    Node::Vco1,
    Node::Vco2,
    Node::Vco3,
    Node::Vco4,
    Node::Noise,
    Node::Mix,
    Node::Filter,
    Node::FilterB,
    Node::Drive,
    Node::Ring,
];
const COLS: [(Input, &str); 15] = [
    (Input::Pitch1, "Pitch 1"),
    (Input::Pitch2, "Pitch 2"),
    (Input::Pitch3, "Pitch 3"),
    (Input::Pitch4, "Pitch 4"),
    (Input::Cutoff, "Cutoff A"),
    (Input::Resonance, "Res A"),
    (Input::CutoffB, "Cutoff B"),
    (Input::ResonanceB, "Res B"),
    (Input::Gain, "Gain"),
    (Input::Rate, "Rate"),
    (Input::DriveCv, "Drive"),
    (Input::Body, "Body"),
    (Input::Presence, "Presence"),
    (Input::BodyLow, "Body Low"),
    (Input::PresenceLow, "Presence Low"),
];

impl DawApp {
    fn lab_matrix_cell(&mut self, src: Node, dst: Input, value: f32) {
        let mut graph = LabPatch::from_params(&self.synth.params).graph;
        match graph.connect(src, dst, value.clamp(-1., 1.)) {
            Ok(()) => {
                self.install_lab_graph(graph);
                self.synth_ui.lab_patchbay = Default::default();
                self.status_message = format!(
                    "{} → {} · {}   {:+.1}%",
                    src.label(),
                    dst.node().label(),
                    dst.label(),
                    100. * graph.amount(src, dst)
                );
            }
            Err(msg) => self.status_message = msg.into(),
        }
    }

    pub(in crate::ui) fn render_lab_matrix(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let graph = LabPatch::from_params(&self.synth.params).graph;
        let preview = self.synth_ui.lab_preview.color.as_ref();
        let group = self.synth_ui.lab_group;
        let active = preview.map(|c| c.index);
        let bypass = preview.is_some_and(|c| c.bypass);
        let depth = preview.map_or(1., |c| c.depth);
        let mut colors = div()
            .w(px(336.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .p(px(8.))
            .gap(px(6.))
            .bg(rgb(ds.panel_dark))
            .rounded(px(5.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().font_weight(FontWeight::BOLD).child("COLOR  /  36"))
                    .child(
                        div()
                            .text_color(rgb(ds.muted))
                            .child("Audition over your patch"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.))
                    .children(GROUPS.iter().enumerate().map(|(i, &name)| {
                        choice_button(ds, name, group == i, ds.cyan)
                            .id(("lab-color-bank", i))
                            .px(px(6.))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.synth_ui.lab_group = i;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    })),
            );
        for i in group * 6..group * 6 + 6 {
            let color = &COLORS[i];
            let selected = active == Some(i);
            colors = colors.child(
                div()
                    .id(("lab-color", i))
                    .cursor_pointer()
                    .flex()
                    .gap(px(7.))
                    .px(px(6.))
                    .items_center()
                    .h(px(25.))
                    .bg(rgb(if selected { ds.panel } else { ds.bg }))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(if selected { ds.cyan } else { ds.border }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.audition_lab_color(i, depth, false);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_color(rgb(if selected { ds.cyan } else { ds.muted }))
                            .child(format!("{:02}", i + 1)),
                    )
                    .child(div().flex_1().child(color.name))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(rgb(ds.muted))
                            .child(format!(
                                "{} → {}",
                                color.routes[0].0.label(),
                                color.routes[0].1.label()
                            )),
                    ),
            );
        }
        if let Some(index) = active {
            let set = Rc::new(cx.listener(move |this, f: &f32, _, cx| {
                this.audition_lab_color(index, *f, false);
                cx.notify();
            }));
            let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                this.audition_lab_color(index, 1., false);
                cx.notify();
            }));
            colors = colors
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child("Amount")
                        .child(div().flex_1().child(slider_bar(
                            TreeStyle::from(ds),
                            ds.orange,
                            ElementId::from("lab-color-depth"),
                            depth,
                            set,
                            reset,
                        )))
                        .child(format!("{:.0}%", 100. * depth)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.))
                        .child(
                            choice_button(ds, "Original", bypass, ds.orange)
                                .id("lab-color-original")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.audition_lab_color(index, depth, !bypass);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            choice_button(ds, "Keep", false, ds.cyan)
                                .id("lab-color-keep")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.synth_ui.lab_preview.color = None;
                                        this.status_message =
                                            "Matrix · Current sound kept as the base".into();
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(div().text_color(rgb(ds.cyan)).child(COLORS[index].name)),
                )
                .child(
                    div()
                        .text_color(rgb(ds.muted))
                        .text_size(px(10.))
                        .child(COLORS[index].hint),
                );
        } else {
            colors=colors.child(div().text_color(rgb(ds.muted)).child("Choose a color and adjust Amount. Compare with Original. Keep the color before saving or switching tracks."));
        }
        let mut grid = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(1060.))
            .gap(px(2.))
            .p(px(7.))
            .bg(rgb(ds.panel_dark))
            .rounded(px(5.))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .child("MODULATION / AUDIO"),
                    )
                    .child(div().text_color(rgb(ds.muted)).child(
                        "Click to add or remove   ·   Scroll for depth   ·   Right-click to invert",
                    )),
            )
            .child(
                div()
                    .flex()
                    .gap(px(3.))
                    .h(px(20.))
                    .items_center()
                    .child(div().w(px(84.)).text_color(rgb(ds.muted)).child("Source"))
                    .children(COLS.map(|(input, label)| {
                        div()
                            .flex_1()
                            .when(input == Input::PresenceLow, |e| e.text_size(px(9.)))
                            .text_center()
                            .text_color(rgb(ds.muted))
                            .child(label)
                    })),
            );
        for src in ROWS {
            grid = grid.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .h(px(22.))
                    .child(div().w(px(84.)).child(src.label()))
                    .children(COLS.map(|(dst, _)| {
                        let v = graph.amount(src, dst);
                        let on = v != 0.;
                        let ok = on || graph.allows(src, dst);
                        let ink = if v < 0. { ds.orange } else { ds.cyan };
                        div()
                            .id(("lab-cv", src as usize * 32 + dst as usize))
                            .flex_1()
                            .h(px(21.))
                            .rounded(px(3.))
                            .text_center()
                            .line_height(px(20.))
                            .bg(rgb(if on {
                                crate::ui::design::blend_color(ds.panel, ink, 19)
                            } else {
                                ds.bg
                            }))
                            .text_color(rgb(if on { ink } else { ds.muted }))
                            .when(!ok, |e| e.opacity(0.33))
                            .child(if on {
                                format!("{:+.1}", v * 100.)
                            } else if ok {
                                "·".into()
                            } else {
                                "—".into()
                            })
                            .when(ok, |e| {
                                e.cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.lab_matrix_cell(
                                                src,
                                                dst,
                                                if on { 0. } else { 0.15 },
                                            );
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Right,
                                        cx.listener(move |this, _, _, cx| {
                                            this.lab_matrix_cell(
                                                src,
                                                dst,
                                                if on { -v } else { -0.15 },
                                            );
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    )
                                    .on_scroll(cx.listener(
                                        move |this, event: &gpui::ScrollEvent, _, cx| {
                                            let y = f32::from(event.delta.pixel_delta(px(20.)).y);
                                            if y != 0. {
                                                let step = if event.modifiers.shift {
                                                    0.001
                                                } else {
                                                    0.02
                                                };
                                                this.lab_matrix_cell(
                                                    src,
                                                    dst,
                                                    v + y.signum() * step,
                                                );
                                                cx.stop_propagation();
                                                cx.notify();
                                            }
                                        },
                                    ))
                            })
                    })),
            );
        }
        div()
            .id("lab-matrix")
            .overflow_x_scroll()
            .w_full()
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .w_full()
                    .min_w(px(1415.))
                    .gap(px(6.))
                    .p(px(6.))
                    .text_size(px(11.))
                    .text_color(rgb(ds.text))
                    .child(colors)
                    .child(grid),
            )
    }
}

#[cfg(test)]
#[test]
fn lab440_matrix_exposes_signed_audio_sends_for_every_valid_source() {
    use elevate::devices::lab440::graph::Graph;
    for dst in [
        Input::Body,
        Input::Presence,
        Input::BodyLow,
        Input::PresenceLow,
    ] {
        assert!(COLS.contains(&(dst, dst.label())));
        for src in Node::ALL {
            let mut graph = Graph::empty();
            if !graph.allows(src, dst) {
                continue;
            }
            assert!(ROWS.contains(&src), "{src:?}");
            graph.connect(src, dst, -0.15).unwrap();
            assert_eq!(graph.amount(src, dst), -0.15);
            graph.connect(src, dst, 0.).unwrap();
            assert!(!graph.connected(dst));
        }
    }
}
