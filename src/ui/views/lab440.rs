//! Native Lab 440 front panel. All edits travel through the synth's parameter controller.
mod engraving;
mod variation;
use crate::ui::{
    DawApp, DesignSystem,
    components::knob::{self, KnobSpec},
    synth::SynthKnobDrag,
};
use elevate::devices::{
    lab440::{self as rc, LabPatch},
    synth::param,
};
use gpui::{
    Background, Bounds, BoxShadow, Context, Div, FontWeight, IntoElement, MouseButton,
    MouseDownEvent, ScrollEvent, canvas, div, fill, linear_color_stop, linear_gradient, point,
    prelude::*, px, rgb, rgba, size,
};

const INK: u32 = 0x292722;
const ORANGE: u32 = 0xe3542b;
const HEIGHT: f32 = 276.;
const CELL: f32 = 84.;

fn gradient(angle: f32, start: u32, end: u32) -> Background {
    linear_gradient(
        angle,
        linear_color_stop(rgb(start), 0.),
        linear_color_stop(rgb(end), 1.),
    )
}

// A side cheek is a single canvas. Grain follows the board, independent of note activity.
fn walnut(right: bool) -> impl IntoElement {
    div()
        .relative()
        .w(px(24.))
        .h_full()
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(px(5.))
        .bg(gradient(if right { 270. } else { 90. }, 0x8e6145, 0x4b2b1e))
        .shadow(vec![
            BoxShadow::new(px(1.), px(1.), rgba(0xffe5c462).into()).inset(),
            BoxShadow::new(px(-2.), px(-3.), rgba(0x170a0688).into())
                .blur_radius(px(4.))
                .inset(),
        ])
        .child(engraving::grain(right).size_full())
}

fn vent() -> impl IntoElement {
    canvas(
        |_, _, _| (),
        |b, (), window, _| {
            let center = b.left() + b.size.width * 0.5;
            for i in 0..36 {
                let x = center + px((i as f32 - 17.5) * 9. - 1.75);
                for (offset, color) in [(1., 0x55544f), (0., 0x0d0e0d)] {
                    window.paint_quad(
                        fill(
                            Bounds::new(
                                point(x, b.top() + px(5. + offset)),
                                size(px(3.5), px(12.)),
                            ),
                            rgb(color),
                        )
                        .corner_radii(px(1.75)),
                    );
                }
            }
        },
    )
    .w_full()
    .h(px(23.))
    .flex_shrink_0()
}

fn screw() -> Div {
    div()
        .size(px(9.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(gradient(215., 0x85817c, 0x171716))
        .border_1()
        .border_color(rgb(0x393631))
        .child(div().w(px(5.)).h(px(1.)).bg(rgb(0x141413)))
}

fn brand(playing: bool) -> Div {
    div()
        .w_full()
        .flex()
        .flex_shrink_0()
        .h(px(30.))
        .px(px(10.))
        .items_center()
        .gap(px(10.))
        .child(screw())
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(3.))
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .child("sevenpitch")
                .child(div().size(px(5.)).mt(px(5.)).rounded_full().bg(rgb(ORANGE))),
        )
        .child(div().flex_1().h(px(1.)).bg(rgb(0xb8b2a6)))
        .child(
            div()
                .size(px(7.))
                .rounded_full()
                .bg(rgb(if playing { 0xff642b } else { 0x976b56 }))
                .when(playing, |el| {
                    el.shadow(vec![
                        BoxShadow::new(px(0.), px(0.), rgba(0xff5605be).into())
                            .blur_radius(px(6.))
                            .spread_radius(px(1.)),
                    ])
                }),
        )
        .child(
            div()
                .font_weight(FontWeight::BOLD)
                .text_size(px(10.))
                .child("LAB 440"),
        )
        .child(screw())
}

fn panel_dial(ds: &DesignSystem, id: u16, fraction: f32) -> Div {
    let orange = matches!(id, rc::CUTOFF | rc::variation::FILTER_DRIFT);
    let d = engraving::diameter(orange);
    let mut material = ds.clone();
    material.text = 0xfffaf0;
    material.panel = if orange { 0xe45a2b } else { 0x1c1d1e };
    material.panel_dark = if orange { 0x9b2e10 } else { 0x000000 };
    let spec = KnobSpec {
        fraction,
        diameter: d,
        bipolar: matches!(id, rc::TUNE | rc::SHAPE),
        color: if orange { 0xff8550 } else { 0x565654 },
    };
    div()
        .relative()
        .size(px(66.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(
            div()
                .absolute()
                .top(px((66. - d) / 2. + 4.))
                .left(px((66. - d) / 2. + 1.))
                .size(px(d - 2.))
                .rounded_full()
                .bg(if orange {
                    gradient(80., 0xa53517, 0xe86737)
                } else {
                    gradient(80., 0x151516, 0x404040)
                })
                .shadow(vec![
                    BoxShadow::new(px(-4.), px(5.), rgba(0x47281359).into()).blur_radius(px(5.)),
                    BoxShadow::new(px(-1.), px(1.), rgba(0x1d0e0699).into()).blur_radius(px(2.)),
                ]),
        )
        .child(engraving::bezel(orange).absolute().inset_0().size_full())
        .child(knob::rotary_knob(&material, spec))
        .child(
            div()
                .absolute()
                .top(px((66. - d) / 2. + 4.))
                .left(px((66. - d) / 2. + 4.))
                .size(px(d - 8.))
                .rounded_full()
                .bg(linear_gradient(
                    226.,
                    linear_color_stop(rgba(0xfffefa3a), 0.),
                    linear_color_stop(rgba(0x00000017), 1.),
                ))
                .shadow(vec![
                    BoxShadow::new(px(0.), px(1.), rgba(0xffffff36).into()).inset(),
                ]),
        )
}

struct Dial(u16, &'static str, String);

fn percent(x: f32) -> String {
    format!("{:.0}%", 100. * x)
}
fn time(x: f32) -> String {
    if x < 1. {
        format!("{:.0} ms", 1000. * x)
    } else {
        format!("{x:.2} s")
    }
}

impl DawApp {
    fn lab440_dial(
        &self,
        Dial(param_id, label, value): Dial,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let current = self.synth.params.get_param(param_id);
        let active = self
            .synth_ui
            .knob_drag
            .is_some_and(|d| d.param_id == param_id);
        let dial = panel_dial(&self.ds, param_id, current);
        div()
            .id(("lab440-dial", param_id as usize))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_1()
            .min_w(px(CELL))
            .h(px(96.))
            .cursor(gpui::CursorStyle::ResizeUpDown)
            .rounded(px(5.))
            .hover(|s| s.bg(rgba(0x84400e0e)))
            .child(dial)
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(label),
            )
            .child(
                div()
                    .font_family("monospace")
                    .text_size(px(10.))
                    .line_height(px(13.))
                    .text_color(rgb(if active { 0xae3b15 } else { 0x655b50 }))
                    .child(value),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        let default = if param_id == param::GAIN {
                            0.70
                        } else {
                            rc::default_value(param_id)
                        };
                        this.set_synth_voice_param(param_id, default);
                    } else {
                        this.synth_ui.knob_drag = Some(SynthKnobDrag {
                            param_id,
                            origin_y: event.position.y,
                            start_val: this.synth.params.get_param(param_id),
                            min: 0.,
                            max: 1.,
                        });
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_scroll(cx.listener(move |this, event: &ScrollEvent, _, cx| {
                if !event.modifiers.shift {
                    return;
                }
                let delta = f32::from(event.delta.pixel_delta(px(20.)).y);
                if delta != 0. {
                    let x = this.synth.params.get_param(param_id)
                        + delta.signum() * knob::wheel_step(true);
                    this.set_synth_voice_param(param_id, x.clamp(0., 1.));
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
    }

    pub(in crate::ui) fn render_lab440(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let p = LabPatch::from_params(&self.synth.params);
        let gain = self.synth.params.get_param(param::GAIN);
        let groups = [
            (
                "VCO",
                vec![
                    Dial(rc::TUNE, "Tune", format!("{:+.2} st", p.tune)),
                    Dial(rc::SHAPE, "Pulse", format!("{:+.0}%", p.shape * 100.)),
                    Dial(rc::MIX, "Mix", percent(p.mix)),
                    Dial(rc::TRACK, "VCF A track", percent(p.track)),
                ],
            ),
            (
                "CHARACTER",
                vec![
                    Dial(rc::SAW, "Saw", percent(p.saw)),
                    if p.independent() {
                        Dial(
                            rc::variation::FILTER_DRIFT,
                            "VCF drift",
                            percent(p.variation_amount(rc::variation::FILTER_DRIFT)),
                        )
                    } else {
                        Dial(rc::VINTAGE, "Vintage", percent(p.vintage))
                    },
                    Dial(rc::PUSH, "Push", percent(p.push)),
                    Dial(rc::STRIKE, "Strike", percent(p.strike)),
                ],
            ),
            (
                "PITCH",
                vec![
                    Dial(rc::PITCH_DROP, "Drop", format!("{:.1} st", p.pitch_drop)),
                    Dial(rc::DROP_TIME, "Drop time", time(p.drop_time)),
                ],
            ),
            (
                "VCF A",
                vec![
                    Dial(rc::CUTOFF, "Cutoff", format!("{:.0} Hz", p.cutoff)),
                    Dial(rc::RESONANCE, "Resonance", percent(p.resonance)),
                    Dial(rc::SWEEP, "Sweep", format!("{:.2}", p.sweep)),
                    Dial(rc::FTAU, "Filter decay", time(p.ftau)),
                ],
            ),
            (
                "ENV",
                vec![
                    Dial(rc::ATTACK, "Attack", time(p.attack)),
                    Dial(rc::DECAY, "Decay", time(p.decay)),
                    Dial(rc::SUSTAIN, "Sustain", percent(p.sustain)),
                    Dial(rc::RELEASE, "Release", time(p.release)),
                ],
            ),
            (
                "OUT",
                vec![
                    Dial(rc::DRIVE, "Drive", percent(p.drive)),
                    Dial(param::GAIN, "Level", percent(gain)),
                    Dial(rc::ENSEMBLE, "Ensemble", percent(p.ensemble)),
                    Dial(
                        rc::SPEED,
                        "Speed",
                        format!("{:.2} Hz", 0.12 + 1.88 * p.speed * p.speed),
                    ),
                ],
            ),
        ];
        let mut modules = div().flex().h(px(214.)).w_full().px(px(12.));
        for (index, (title, controls)) in groups.into_iter().enumerate() {
            let cols = controls.len() / 2;
            let mut group = div()
                .flex()
                .flex_col()
                .flex_grow(cols as f32)
                .min_w(px(CELL * cols as f32 + 8.))
                .px(px(4.))
                .when(index != 0, |el| el.border_l_1().border_color(rgb(0xbdb6a8)))
                .child(
                    div()
                        .w_full()
                        .text_center()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(13.))
                        .line_height(px(19.))
                        .child(title),
                );
            let mut controls = controls.into_iter();
            for _ in 0..2 {
                let mut row = div().flex().w_full().justify_around();
                for dial in controls.by_ref().take(cols) {
                    row = row.child(self.lab440_dial(dial, cx));
                }
                group = group.child(row);
            }
            modules = modules.child(group);
        }
        self.lab_case(modules, 11. * CELL + 135.)
    }

    fn lab_case(&self, modules: Div, min_width: f32) -> impl IntoElement + use<> {
        let body = div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_w_0()
            .bg(gradient(180., 0x3b3a39, 0x171716))
            .child(vent())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .h(px(HEIGHT - 31.))
                    .text_color(rgb(INK))
                    .bg(gradient(118., 0xe6e0d2, 0xfaf7ef))
                    .child(brand(self.synth.active_note_count() > 0))
                    .child(modules),
            );
        div()
            .id("lab440-case")
            .w_full()
            .flex_shrink_0()
            .overflow_x_scroll()
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(px(HEIGHT))
                    .min_w(px(min_width))
                    .child(walnut(false))
                    .child(body)
                    .child(walnut(true)),
            )
    }
}
