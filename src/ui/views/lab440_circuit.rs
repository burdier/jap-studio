//! Under the lid: component trims and live patch routing.
use super::synth_control::VoiceControl;
use crate::ui::{
    DawApp, DesignSystem,
    components::button::{badge_tag, led_dot, pill_button},
    design::blend_color,
};
use elevate::devices::lab440::{self, LabPatch};
use gpui::{
    Bounds, Context, Div, FontWeight, IntoElement, PathBuilder, Pixels, Point, Render, Window,
    canvas, div, fill, point, prelude::*, px, rgb, rgba, size,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
struct Route {
    id: u16,
    from: &'static str,
    to: &'static str,
    off: &'static str,
    color: u32,
    connected: bool,
}

#[derive(Clone)]
struct Plug {
    route: Route,
    source: bool,
    origin: Rc<Cell<Point<Pixels>>>,
}

impl Render for Plug {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let from = self.origin.get();
        let color = self.route.color;
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let end = window.mouse_position();
                cable(window, from, end, color);
                window.paint_quad(
                    fill(
                        Bounds::new(end - point(px(5.), px(5.)), size(px(10.), px(10.))),
                        rgb(color),
                    )
                    .corner_radii(px(5.)),
                );
            },
        )
        .size(px(2.))
    }
}

fn cable(window: &mut Window, a: Point<Pixels>, b: Point<Pixels>, color: u32) {
    let dx = (b.x - a.x) * 0.28;
    let edge = blend_color(color, 0x101326, 55);
    for (stroke, ink, y) in [
        (8., 0x030c1166, 2.7),
        (7., (edge << 8) | 255, 0.),
        (5., (color << 8) | 255, 0.),
        (1., (blend_color(color, 0xffffff, 58) << 8) | 255, -1.4),
    ] {
        let lift = point(px(0.), px(y));
        let mut path = PathBuilder::stroke(px(stroke));
        path.move_to(a + lift);
        path.cubic_bezier_to(
            b + lift,
            a + lift + point(dx, px(20.)),
            b + lift + point(-dx, px(20.)),
        );
        if let Ok(p) = path.build() {
            window.paint_path(p, rgba(ink));
        }
    }
}

fn set_route(app: &mut DawApp, id: u16, connected: bool, cx: &mut Context<DawApp>) {
    if (app.synth.params.get_param(id) >= 0.5) != connected {
        app.set_synth_voice_param(id, if connected { 1. } else { 0. });
        cx.notify();
    }
    cx.stop_propagation();
}

fn socket(
    ds: &DesignSystem,
    r: Route,
    source: bool,
    cx: &mut Context<DawApp>,
) -> impl IntoElement + use<> {
    let position = Rc::new(Cell::new(Point::<Pixels>::default()));
    let anchor = position.clone();
    let ink = if r.connected { r.color } else { ds.muted };
    let port = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .size(px(19.))
        .rounded_full()
        .bg(rgb(0x12151a))
        .border_2()
        .border_color(rgb(ink))
        .child(
            canvas(
                move |bounds, _, _| anchor.set(bounds.center()),
                |_, (), _, _| (),
            )
            .absolute()
            .inset_0(),
        )
        .child(led_dot(
            if r.connected { r.color } else { 0x040609 },
            8.,
            r.connected,
        ));
    let label = div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(ds.text))
        .child(if source { r.from } else { r.to });
    let hover = blend_color(ds.panel, r.color, 18);
    div()
        .id(("lab-jack", r.id as usize * 2 + source as usize))
        .flex()
        .items_center()
        .justify_between()
        .w(px(85.))
        .h(px(34.))
        .rounded(px(5.))
        .px(px(6.))
        .bg(rgb(ds.panel_dark))
        .border_1()
        .border_color(rgb(ds.border))
        .cursor(gpui::CursorStyle::OpenHand)
        .hover(move |s| s.bg(rgb(hover)))
        .drag_over::<Plug>(move |s, wire, _, _| {
            if wire.route.id == r.id && wire.source != source {
                s.bg(rgb(hover)).border_color(rgb(r.color))
            } else {
                s
            }
        })
        .on_drag(
            Plug {
                route: r,
                source,
                origin: position,
            },
            |wire, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| wire.clone())
            },
        )
        .on_drop(cx.listener(move |app, wire: &Plug, _, cx| {
            if wire.route.id == r.id && wire.source != source {
                set_route(app, r.id, true, cx);
            }
        }))
        .on_click(cx.listener(move |app, _, _, cx| set_route(app, r.id, !r.connected, cx)))
        .map(|el| {
            if source {
                el.child(label).child(port)
            } else {
                el.child(port).child(label)
            }
        })
}

fn route_row(ds: &DesignSystem, r: Route, cx: &mut Context<DawApp>) -> Div {
    let track = div()
        .relative()
        .h(px(48.))
        .flex_1()
        .flex()
        .items_center()
        .justify_center()
        .when(r.connected, |el| {
            el.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let y = bounds.center().y;
                        let a = point(bounds.left() - px(16.5), y);
                        let b = point(bounds.right() + px(16.5), y);
                        cable(window, a, b, r.color);
                        for x in [a.x + px(7.), b.x - px(24.)] {
                            for (dy, h, color) in [
                                (-5., 10., 0x151a20),
                                (-4., 8., r.color),
                                (-3., 1.5, blend_color(r.color, 0xffffff, 60)),
                            ] {
                                window.paint_quad(
                                    fill(
                                        Bounds::new(point(x, y + px(dy)), size(px(17.), px(h))),
                                        rgb(color),
                                    )
                                    .corner_radii(px(2.)),
                                );
                            }
                        }
                    },
                )
                .absolute()
                .inset_0(),
            )
        })
        .when(!r.connected, |el| el.child(badge_tag(ds, r.off, ds.orange)));
    div()
        .flex()
        .items_center()
        .w_full()
        .child(socket(ds, r, true, cx))
        .child(
            track
                .id(("lab-lead", r.id as usize))
                .cursor_pointer()
                .on_click(cx.listener(move |app, _, _, cx| set_route(app, r.id, !r.connected, cx))),
        )
        .child(socket(ds, r, false, cx))
}

// Silkscreen and component bodies share one canvas. Each trim beneath it maps to
// its own populated footprint. Copper lanes are illustrative, not patch targets.
fn pcb() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            let at = |x: f32, y: f32| point(bounds.left() + px(x), bounds.top() + px(y));
            let mut rect = |x, y, w: f32, h: f32, radius, ink| {
                window.paint_quad(
                    fill(Bounds::new(at(x, y), size(px(w), px(h))), rgb(ink))
                        .corner_radii(px(radius)),
                );
            };
            for i in 0..4 {
                let x = 44. + i as f32 * 88.;
                for off in [-10., 10.] {
                    rect(x + off - 1., 5., 2., 59., 0., 0x347766);
                    rect(x + off - 3., 4., 6., 6., 3., 0xb19a5d);
                    rect(x + off - 3., 59., 6., 6., 3., 0xb19a5d);
                }
                if i < 3 {
                    rect(x + 10., 14., 68., 2., 0., 0x347766);
                    rect(x + 10., 52., 68., 2., 0., 0x347766);
                }
            }
            // Trim resistor, stacked film capacitor, regulator and comparator.
            rect(15., 32., 58., 3., 1., 0xb3b8a9);
            rect(25., 26., 38., 15., 5., 0xe0bc87);
            for (x, color) in [
                (31., 0x72402e),
                (38., 0x156730),
                (46., 0xe48431),
                (55., 0xffdf8b),
            ] {
                rect(x, 26., 3., 15., 0., color);
            }
            rect(113., 20., 38., 27., 4., 0x734321);
            rect(113., 19., 38., 25., 4., 0xd58432);
            rect(117., 21., 30., 3., 1., 0xffc26e);
            for x in [210., 220., 230.] {
                rect(x - 2., 37., 4., 14., 1., 0xbdbcb5);
            }
            rect(202., 17., 36., 25., 3., 0x11191c);
            rect(204., 17., 32., 7., 2., 0x909f9c);
            rect(217., 17.5, 6., 6., 3., 0x192621);
            for n in 0..6 {
                rect(286. + 8. * n as f32, 15., 4., 37., 1., 0x9eadad);
            }
            rect(281., 21., 54., 25., 3., 0x0c1419);
            rect(282., 21., 52., 3., 1., 0x35434a);
            rect(286., 36., 5., 5., 3., 0x717f84);
        },
    )
    .w(px(352.))
    .h(px(69.))
}

// One pair per pole and a shared feedback path. Illustrative board view.
fn filter_board(ota: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, (), w, _| {
            let mut rect = |x: f32, y: f32, dx: f32, dy: f32, r: f32, color| {
                w.paint_quad(
                    fill(
                        Bounds::new(
                            point(b.left() + px(x), b.top() + px(y)),
                            size(px(dx), px(dy)),
                        ),
                        rgb(color),
                    )
                    .corner_radii(px(r)),
                );
            };
            let copper = 0xb19e60;
            for y in [16., 48.] {
                rect(10., y, 456., 2., 1., copper);
            }
            rect(12., 59., 452., 2., 1., copper);
            for x in [12., 462.] {
                rect(x, 17., 2., 44., 1., copper);
                for y in [17., 49., 60.] {
                    rect(x - 2., y - 3., 6., 6., 3., 0xedc87e);
                    rect(x, y - 1., 2., 2., 1., 0x173e36);
                }
            }
            if ota {
                for x in [132., 344.] {
                    for j in 0..8 {
                        let pin = x - 60. + j as f32 * 10.;
                        rect(pin - 2., 15., 4., 36., 1., 0xb9bab0);
                    }
                    rect(x - 67., 20., 84., 26., 3., 0x0e171d);
                    rect(x - 66., 20., 81., 3., 1., 0x465051);
                    rect(x - 61., 35., 5., 5., 2.5, 0x9aada6);
                    rect(x + 55., 16., 3., 33., 1., 0xcfd3ca);
                    rect(x + 43., 21., 26., 25., 4., 0xb44d20);
                    rect(x + 44., 21., 24., 18., 3., 0xe58636);
                    rect(x + 46., 23., 18., 3., 1., 0xffcb84);
                }
                return;
            }
            for x in [66., 181., 296., 411.] {
                rect(x - 1., 17., 2., 32., 1., 0xcfd3ca);
                for offset in [-24., 24.] {
                    let q = x + offset;
                    for pin in [-6., 0., 6.] {
                        rect(q + pin - 1.5, 16., 3., 34., 1., 0xc2c3b9);
                    }
                    rect(q - 10., 21., 21., 23., 7., 0x0a1516);
                    rect(q - 10., 21., 21., 8., 2., 0x414c4c);
                    rect(q - 9., 21., 18., 2., 1., 0x919b91);
                    rect(q - 2., 33., 4., 4., 2., 0x232f2e);
                }
                rect(x - 10., 21., 21., 26., 4., 0x102827);
                rect(x - 10., 20., 20., 24., 4., 0xc55429);
                rect(x - 9., 20., 18., 18., 4., 0xe58636);
                rect(x - 7., 22., 14., 3., 1., 0xffca86);
            }
        },
    )
    .w(px(476.))
    .h(px(69.))
}

impl DawApp {
    pub(in crate::ui) fn render_lab440_circuit(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = LabPatch::from_params(&self.synth.params);
        let routes = [
            Route {
                id: lab440::FILTER_CONNECTED,
                from: "VCO",
                to: "VCF A",
                off: "Direct to VCA",
                connected: p.filter_connected,
                color: 0xff7749,
            },
            Route {
                id: lab440::ENVELOPE_CONNECTED,
                from: "ENV",
                to: "VCF A CV",
                off: "No sweep",
                connected: p.envelope_connected,
                color: 0xbf91ff,
            },
            Route {
                id: lab440::OUTPUT_CONNECTED,
                from: "VCA",
                to: "OUT",
                off: "Silent",
                connected: p.output_connected,
                color: 0x38d0cb,
            },
        ];
        let physical = p.ladder || p.bandpass;
        let board = self.synth_ui.lab_board;
        let trims = if board != 0 {
            let base = [
                lab440::SECOND_LEVEL,
                lab440::THIRD_LEVEL,
                lab440::FOURTH_LEVEL,
            ][board - 1];
            [
                (base, "Level ±", ds.orange),
                (base + 1, "Interval", ds.cyan),
                (base + 2, "Pulse", ds.accent),
                (base + 3, "Mix", ds.orange),
            ]
        } else {
            [
                (lab440::RESISTANCE, "R1 · Time", ds.orange),
                (lab440::CAPACITANCE, "C1 · Bank", ds.cyan),
                (lab440::RAIL, "Supply", ds.accent),
                (lab440::IMPERFECTIONS, "Non-ideal", ds.orange),
            ]
        };
        let title = |name: &'static str| {
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(ds.text))
                .child(name)
        };
        let note = |text: &'static str| {
            div()
                .text_size(px(10.))
                .text_color(rgb(ds.muted))
                .child(text)
        };
        let panel = || {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .p(px(9.))
                .rounded(px(6.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.border))
        };
        let left = panel()
            .w(px(374.))
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title("01    VCO"))
                    .child(
                        div().flex().gap(px(4.)).children(
                            [
                                (0, "Shared"),
                                (
                                    1,
                                    if p.second_level != 0. {
                                        "VCO 2 •"
                                    } else {
                                        "VCO 2"
                                    },
                                ),
                                (
                                    2,
                                    if p.third.level != 0. {
                                        "VCO 3 •"
                                    } else {
                                        "VCO 3"
                                    },
                                ),
                                (
                                    3,
                                    if p.fourth.level != 0. {
                                        "VCO 4 •"
                                    } else {
                                        "VCO 4"
                                    },
                                ),
                            ]
                            .map(|(selected, label)| {
                                pill_button(ds, label, selected == board, ds.cyan)
                                    .id(("lab-board", selected as usize))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.synth_ui.lab_board = selected;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }))
                            }),
                        ),
                    ),
            )
            .child(
                div()
                    .w(px(352.))
                    .bg(rgb(0x173e36))
                    .rounded(px(4.))
                    .child(pcb()),
            )
            .child(
                div()
                    .flex()
                    .w(px(352.))
                    .justify_around()
                    .children(trims.map(|(id, label, color)| {
                        self.render_voice_control(
                            VoiceControl::macro_dial(id, label, lab440::default_value(id), color),
                            cx,
                        )
                    })),
            )
            .child(note(if board != 0 {
                "Zero mutes this VCO  ·  Negative levels invert polarity"
            } else {
                "Drag to trim  ·  Shift + wheel for fine steps  ·  Double-click to reset"
            }));
        let vcf =
            panel()
                .w(px(498.))
                .flex_shrink_0()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(title("02    VCF A"))
                        .child(div().flex().gap(px(4.)).children(
                            [(0u8, "Classic"), (2, "BJT Ladder"), (1, "OTA Band")].map(
                                |(pos, label)| {
                                    let active = match pos {
                                        2 => p.ladder,
                                        1 => p.bandpass,
                                        _ => !physical,
                                    };
                                    pill_button(ds, label, active, ds.orange)
                                        .id(("lab-filter", pos as usize))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            if !active {
                                                this.set_synth_voice_param(
                                                    lab440::FILTER_MODEL,
                                                    pos as f32 * 0.5,
                                                );
                                                cx.notify();
                                            }
                                            cx.stop_propagation();
                                        }))
                                },
                            ),
                        ))
                        .child(
                            pill_button(
                                ds,
                                "VCF B →",
                                p.graph.connected(lab440::graph::Input::FilterB),
                                ds.cyan,
                            )
                            .id("lab-edit-vcf-b")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.open_filter_b();
                                cx.stop_propagation();
                                cx.notify();
                            })),
                        ),
                )
                .child(
                    div()
                        .w(px(476.))
                        .bg(rgb(0x173e36))
                        .rounded(px(4.))
                        .when(!physical, |e| e.opacity(0.45))
                        .child(filter_board(p.bandpass)),
                )
                .when(physical, |e| {
                    e.child(
                    div().flex().w(px(476.)).justify_around().children(
                        [
                            (lab440::FILTER_CAP, if p.bandpass {"C2–3"} else {"C2–5"}, ds.cyan),
                            (lab440::TEMPERATURE, "Temp", ds.accent),
                            (lab440::SNAP, "Snap", ds.orange),
                            (lab440::SNAP_TAU, "Snap time", ds.orange),
                            (lab440::RES_HIT,"Res hit",ds.accent),
                            (lab440::RES_TIME,"Res time",ds.accent),
                        ]
                        .map(|(id, label, color)| {
                            self.render_voice_control(
                                VoiceControl::macro_dial(
                                    id,
                                    label,
                                    lab440::default_value(id),
                                    color,
                                ),
                                cx,
                            )
                        }),
                    ),
                )
                .child(note(if !p.graph.connected(lab440::graph::Input::Filter) {
                    "Connect the mixer to VCF A to hear this filter."
                } else if !p.graph.connected(lab440::graph::Input::Cutoff) {
                    "Connect Filter ENV to Cutoff A to hear Snap and Res hit."
                } else {
                    "Snap opens the filter  ·  Res hit changes resonance at the start of each note"
                }))
                })
                .when(!physical, |e| {
                    e.child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(5.))
                            .child(title("Classic filter active"))
                            .child(note(
                                "Choose BJT Ladder or OTA Band for component and attack controls.",
                            )),
                    )
                });
        let right = panel()
            .flex_1()
            .min_w(px(338.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(title("03    Patch bay"))
                    .child(badge_tag(
                        ds,
                        if !p.output_connected {
                            "Output unplugged"
                        } else if !p.filter_connected {
                            "Filter bypassed"
                        } else if !p.envelope_connected {
                            "Static filter"
                        } else if p.sweep <= 0. && (!physical || (p.snap <= 0. && p.res_hit == 0.))
                        {
                            "Sweep at zero"
                        } else {
                            "Through filter"
                        },
                        if p.output_connected {
                            ds.cyan
                        } else {
                            ds.orange
                        },
                    )),
            )
            .children(routes.map(|r| route_row(ds, r, cx)))
            .child(note(
                "Click a jack to toggle  ·  Drag between matching jacks to connect",
            ));
        let right = if p.graph.is_legacy() {
            right.into_any_element()
        } else {
            panel()
                .flex_1()
                .min_w(px(338.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(title("03    Custom patch"))
                        .child(
                            pill_button(ds, "Edit cables →", false, ds.cyan)
                                .id("lab-circuit-routing")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.synth_ui.lab_tab = crate::ui::synth::LabTab::Cables;
                                    cx.notify();
                                })),
                        ),
                )
                .when(!p.graph.audible(), |e| {
                    e.child(note("No audio path to OUT"))
                })
                .child(
                    div()
                        .id("lab-custom-wires")
                        .max_h(px(164.))
                        .overflow_y_scroll()
                        .children(p.graph.iter().map(|w| {
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(11.))
                                .text_color(rgb(ds.text))
                                .child(format!(
                                    "{} → {} · {}",
                                    w.from.label(),
                                    w.to.node().label(),
                                    w.to.label()
                                ))
                                .child(
                                    div()
                                        .text_color(rgb(if w.amount < 0. {
                                            ds.orange
                                        } else {
                                            ds.cyan
                                        }))
                                        .child(format!("{:+.1}%", 100. * w.amount)),
                                )
                        })),
                )
                .into_any_element()
        };
        div()
            .id("lab440-circuit")
            .w_full()
            .flex_shrink_0()
            .overflow_x_scroll()
            .child(
                div()
                    .min_w(px(1228.))
                    .w_full()
                    .flex()
                    .gap(px(8.))
                    .child(left)
                    .child(vcf)
                    .child(right),
            )
    }
}
