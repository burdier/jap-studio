//! Editable bipolar patterns and musical timing for Vitalis LFOs.
use super::synth_control::VoiceControl;
use crate::ui::{
    DawApp,
    components::{
        button::{choice_button, pill_button},
        curve_overlay::{CurvePath, paint::paint_curve},
    },
    synth_mods::{SynthCanvasDrag, mod_source_color},
};
use elevate::devices::synth::{LFO_POINTS, LfoShape, LfoTiming, ModSource, lfo_rate_hz, param};
use gpui::{
    Bounds, Context, Corners, Div, Edges, MouseButton, MouseDownEvent, Pixels, canvas, div, fill,
    point, prelude::*, px, quad, rgb, rgba, size,
};
use std::{cell::Cell, rc::Rc};

impl DawApp {
    pub(super) fn render_vital_lfos_card(&self, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let vp = &self.synth.params.voice;
        let lfo_idx = self.synth_ui.selected_lfo.min(1);
        let lfo_source = if lfo_idx == 0 {
            ModSource::Lfo1
        } else {
            ModSource::Lfo2
        };
        let (shape, rate, sync, retrig, shape_pid, rate_pid, sync_pid, retrig_pid) = if lfo_idx == 0
        {
            (
                vp.lfo1_shape,
                vp.lfo1_rate,
                vp.lfo1_sync,
                vp.lfo1_retrigger,
                param::LFO1_SHAPE,
                param::LFO1_RATE,
                param::LFO1_SYNC,
                param::LFO1_RETRIGGER,
            )
        } else {
            (
                vp.lfo2_shape,
                vp.lfo2_rate,
                vp.lfo2_sync,
                vp.lfo2_retrigger,
                param::LFO2_SHAPE,
                param::LFO2_RATE,
                param::LFO2_SYNC,
                param::LFO2_RETRIGGER,
            )
        };

        let timing = vp.lfo_timing[lfo_idx];
        let hz = lfo_rate_hz(rate, sync, self.timeline.tempo.bpm() as f32, timing);
        let division = ["4/1", "2/1", "1/1", "1/2", "1/4", "1/8", "1/16", "1/32"]
            [((rate * 7.).round() as usize).min(7)];
        let rate_tag = if sync {
            format!("{division}  ·  {hz:.2} Hz")
        } else {
            format!("{hz:.2} Hz")
        };
        let color = mod_source_color(lfo_source, ds);
        let points = vp.lfo_points[lfo_idx];
        let editable = matches!(shape, LfoShape::Curve | LfoShape::Steps);
        let phase = self.synth_ui.lfo_epoch[lfo_idx]
            .filter(|_| self.synth.active_note_count() > 0)
            .map(|t| (t.elapsed().as_secs_f32() * hz).fract());
        let grid = ds.text;
        let bg = ds.arrangement_surface();
        let area = Rc::new(Cell::new(Bounds::<Pixels>::default()));
        let plot = area.clone();
        let lfo_canvas = div()
            .w_full()
            .h(px(118.))
            .flex_shrink_0()
            .rounded(px(ds.radius_sm))
            .bg(rgb(bg))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .when(editable, |el| {
                el.cursor(gpui::CursorStyle::Crosshair).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        let drag = SynthCanvasDrag::LfoDraw {
                            index: lfo_idx,
                            bounds: area.get(),
                            stepped: shape == LfoShape::Steps,
                            previous: None,
                        };
                        this.apply_synth_canvas_drag(drag, event.position, false);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
            })
            .child(
                canvas(
                    move |bounds, _, _| {
                        let rect = Bounds::new(
                            point(bounds.left() + px(6.), bounds.top() + px(9.)),
                            size(
                                px((f32::from(bounds.size.width) - 12.).max(1.)),
                                px((f32::from(bounds.size.height) - 18.).max(1.)),
                            ),
                        );
                        plot.set(rect);
                        rect
                    },
                    move |_, rect, window, _| {
                        paint_lfo(rect, shape, &points, phase, color, grid, bg, window)
                    },
                )
                .size_full(),
            );
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p(px(9.))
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
                    .gap_1()
                    .child(div().flex().items_center().gap_1().children(
                        [(0, "LFO 1"), (1, "LFO 2")].into_iter().map(|(idx, t)| {
                            pill_button(ds, t, lfo_idx == idx, color)
                                .id(("vital-lfo-tab", idx))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.synth_ui.selected_lfo = idx;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                        }),
                    ))
                    .child(self.render_mod_source_handle(
                        if lfo_idx == 0 {
                            "lfo1-drag-handle"
                        } else {
                            "lfo2-drag-handle"
                        },
                        lfo_source,
                        if lfo_idx == 0 { "MAP LFO1" } else { "MAP LFO2" },
                        cx,
                    )),
            )
            .child(div().flex().gap(px(3.)).items_center().children(
                LfoShape::ALL.into_iter().enumerate().map(|(i, item)| {
                    let label = ["Sin", "Tri", "Rise", "Fall", "Sqr", "S&H", "Curve", "Steps"][i];
                    choice_button(ds, label, shape == item, color)
                        .flex_1()
                        .px(px(1.))
                        .text_center()
                        .text_size(px(10.))
                        .id(("lfo-shape", i))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_synth_voice_param(shape_pid, i as f32);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                }),
            ))
            .child(lfo_canvas)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .text_size(px(10.))
                    .text_color(rgb(ds.muted))
                    .child(if editable {
                        "Drag to draw · 16 points"
                    } else if shape == LfoShape::Random {
                        "S&H preview · 8 cycles"
                    } else {
                        "1 cycle · bipolar"
                    })
                    .child(
                        div()
                            .text_color(rgb(color))
                            .child(format!("{:.0} ms / cycle", 1000. / hz.max(0.001))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        pill_button(ds, "Sync", sync, color)
                                            .id("lfo-bpm")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_synth_voice_param(
                                                        sync_pid,
                                                        if sync { 0. } else { 1. },
                                                    );
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(div().flex_1().child(self.step_selector(
                                        "lfo-speed",
                                        &rate_tag,
                                        color,
                                        cx,
                                        move |this, delta| {
                                            let rate = this.synth.params.get_param(rate_pid);
                                            let next = if sync {
                                                ((rate * 7.).round() + delta as f32) / 7.
                                            } else {
                                                rate + delta as f32 * 2_f32.ln() / 320_f32.ln()
                                            };
                                            this.set_synth_voice_param(
                                                rate_pid,
                                                next.clamp(0., 1.),
                                            );
                                        },
                                    ))),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .items_center()
                                    .child(
                                        pill_button(ds, "Retrig", retrig, color)
                                            .id("lfo-retrig")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_synth_voice_param(
                                                        retrig_pid,
                                                        if retrig { 0. } else { 1. },
                                                    );
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .when(sync, |row| {
                                        row.children(
                                            ["Straight", "Triplet", "Dotted"]
                                                .into_iter()
                                                .enumerate()
                                                .map(|(i, name)| {
                                                    choice_button(
                                                        ds,
                                                        name,
                                                        timing == LfoTiming::ALL[i],
                                                        color,
                                                    )
                                                    .id(("lfo-timing", i))
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(move |this, _, _, cx| {
                                                            this.set_synth_voice_param(
                                                                param::LFO1_TIMING + lfo_idx as u16,
                                                                i as f32,
                                                            );
                                                            cx.stop_propagation();
                                                            cx.notify();
                                                        }),
                                                    )
                                                }),
                                        )
                                    })
                                    .when(!sync, |row| {
                                        row.child(
                                            div()
                                                .text_color(rgb(ds.muted))
                                                .text_size(px(10.))
                                                .child("Free rate · arrows halve / double"),
                                        )
                                    }),
                            ),
                    )
                    .child(self.render_voice_control(
                        VoiceControl::dial(
                            rate_pid,
                            "Rate",
                            if lfo_idx == 0 { 0.35 } else { 0.22 },
                            color,
                        ),
                        cx,
                    )),
            )
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_lfo(
    rect: Bounds<Pixels>,
    shape: LfoShape,
    points: &[f32; LFO_POINTS],
    phase: Option<f32>,
    color: u32,
    grid: u32,
    bg: u32,
    window: &mut gpui::Window,
) {
    let w = f32::from(rect.size.width);
    let h = f32::from(rect.size.height);
    let at = |x: f32, y: f32| {
        point(
            rect.left() + px(w * x),
            rect.top() + px(h * (0.5 - 0.5 * y)),
        )
    };
    for i in 0..=LFO_POINTS {
        let x = i as f32 / LFO_POINTS as f32;
        let alpha = if i % 4 == 0 { 0x30 } else { 0x10 };
        window.paint_quad(fill(
            Bounds::new(at(x, 1.), size(px(1.), rect.size.height)),
            rgba((grid << 8) | alpha),
        ));
    }
    for y in [-1., -0.5, 0., 0.5, 1.] {
        window.paint_quad(fill(
            Bounds::new(at(0., y), size(rect.size.width, px(1.))),
            rgba((grid << 8) | if y == 0. { 0x50 } else { 0x18 }),
        ));
    }

    let mut path = CurvePath {
        color,
        stroke_px: 2.,
        fill_alpha: 48,
        points: Vec::with_capacity(257),
    };
    let mut push = |x: f32, y: f32| path.points.push((x, 0.5 + 0.5 * y));
    match shape {
        LfoShape::Steps | LfoShape::Random | LfoShape::Square => {
            // S&H holds a single random level per period. Show eight illustrative periods.
            let values: &[f32] = match shape {
                LfoShape::Steps => points,
                LfoShape::Square => &[1., -1.],
                _ => &[0.65, -0.45, 0.85, -0.2, 0.35, -0.8, 0.15, -0.55],
            };
            for (i, &y) in values.iter().enumerate() {
                push(i as f32 / values.len() as f32, y);
                push((i + 1) as f32 / values.len() as f32, y);
            }
        }
        _ => {
            for i in 0..=256 {
                let x = i as f32 / 256.;
                push(x, shape.sample(x, 0., points));
            }
        }
    }
    paint_curve(rect, &path, 0.5, window);
    let dot = |x: f32, y: f32, r: f32, window: &mut gpui::Window| {
        let pos = at(x, y);
        window.paint_quad(quad(
            Bounds::new(
                point(pos.x - px(r), pos.y - px(r)),
                size(px(2. * r), px(2. * r)),
            ),
            Corners::all(px(r)),
            rgb(color),
            Edges::all(px(1.2)),
            rgb(bg),
            gpui::BorderStyle::default(),
        ));
    };
    if matches!(shape, LfoShape::Curve | LfoShape::Steps) {
        let stepped = shape == LfoShape::Steps;
        for (i, &y) in points.iter().enumerate() {
            let x = (i as f32 + if stepped { 0.5 } else { 0. }) / LFO_POINTS as f32;
            dot(x, y, 3.6, window);
        }
        if !stepped {
            dot(1., points[0], 3.6, window);
        }
    }
    if let Some(x) = phase.filter(|_| shape != LfoShape::Random) {
        window.paint_quad(fill(
            Bounds::new(at(x, 1.), size(px(1.5), rect.size.height)),
            rgba((color << 8) | 0xaa),
        ));
        dot(x, shape.sample(x, 0., points), 5., window);
    }
}
