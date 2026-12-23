//! Small performance pads and an LCD view of the current take.
use crate::ui::{
    DawApp,
    components::{slider::slider_bar, tree::TreeStyle},
    toy::Edit,
};
use elevate::musical::toy::Feel;
use gpui::{Context, Div, ElementId, MouseButton, div, prelude::*, px, relative, rgb};
use std::rc::Rc;
const INK: u32 = 0x29243b;

impl DawApp {
    fn toy_key(&self, edit: Edit, color: u32, active: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .min_w_0()
            .h(px(31.))
            .rounded(px(9.))
            .text_size(px(12.))
            .font_weight(gpui::FontWeight::BOLD)
            .bg(rgb(color))
            .text_color(rgb(if color == INK { 0xfff7dc } else { INK }))
            .border_b(px(if active { 1. } else { 3. }))
            .border_color(rgb(if active { INK } else { 0x73564c }))
            .when(active, |v| v.border_2().border_color(rgb(INK)))
            .cursor_pointer()
            .hover(|v| v.opacity(0.86))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |app, _, _, cx| {
                    app.edit_toy(edit, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
    fn toy_sliders(&self, cx: &mut Context<Self>) -> Div {
        let style = TreeStyle {
            panel: INK,
            text: 0xfff5df,
            ..TreeStyle::from(&self.ds)
        };
        let rows = [
            ("toy.wild", 0xff896d),
            ("toy.gravity", 0xbdaaff),
            ("toy.motion", 0x86e5cc),
        ];
        div()
            .w_full()
            .flex()
            .flex_col()
            .bg(rgb(INK))
            .rounded(px(10.))
            .px(px(8.))
            .py(px(5.))
            .text_size(px(11.))
            .text_color(rgb(style.text))
            .children(rows.into_iter().enumerate().map(|(index, (key, tint))| {
                let amount = self.toy.knobs[index];
                let set = Rc::new(cx.listener(move |this, n: &f32, _, cx| {
                    this.toy_slider(index, Some((*n * 100.).round() as u8), cx);
                    cx.notify();
                }));
                let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                    this.toy_slider(index, None, cx);
                    cx.notify();
                }));
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .h(px(18.))
                    .gap(px(6.))
                    .child(div().w(px(77.)).child(self.tr(key)))
                    .child(div().flex_1().min_w_0().child(slider_bar(
                        style,
                        tint,
                        ElementId::from(("hey-toy-slider", index)),
                        f32::from(amount) / 100.,
                        set,
                        reset,
                    )))
                    .child(
                        div()
                            .w(px(36.))
                            .text_right()
                            .text_color(rgb(tint))
                            .child(format!("{amount}%")),
                    )
            }))
    }

    pub(in crate::ui::views) fn toy_panel(&self, cx: &mut Context<Self>) -> Div {
        let toy = &self.toy;
        let colors = [0x86e5cc, 0xbdaaff, 0xff896d];
        let pads = [
            (Feel::Space, "– ᴗ –", "toy.space"),
            (Feel::Answer, "• ◡ •", "toy.answer"),
            (Feel::Tension, "> ◇ <", "toy.tension"),
        ];
        let row = || div().flex().items_center().gap(px(6.)).w_full();
        let busy = toy.preview.is_some() || toy.job.is_some();
        let mut lcd = div()
            .relative()
            .w_full()
            .h(px(51.))
            .overflow_hidden()
            .rounded(px(5.))
            .bg(rgb(0x19192b));
        let beat_ticks = self.timeline.meter.ticks_per_beat();
        let two_bars = 2 * self.timeline.meter.ticks_per_bar();
        let source_ticks = self.timeline.midi_clip.as_ref().map_or(0, |clip| {
            (clip.duration_beats() * elevate::musical::time::PPQ as f64).round() as i64
        });
        let pinned = toy.pinned.is_some();
        let span = toy
            .sketch
            .as_ref()
            .map_or(beat_ticks * 16, |s| s.backing.length().0);
        for beat in 1..=(span - 1) / beat_ticks {
            lcd = lcd.child(
                div()
                    .absolute()
                    .left(relative((beat * beat_ticks) as f32 / span as f32))
                    .w(px(1.))
                    .h_full()
                    .bg(rgb(
                        if beat % i64::from(self.timeline.meter.numerator()) == 0 {
                            0x474157
                        } else {
                            0x2a283d
                        },
                    )),
            );
        }
        if let Some(s) = &toy.sketch {
            let length = span as f32;
            if pinned {
                lcd = lcd.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .h(px(2.))
                        .w(relative((two_bars as f32 / length).min(1.)))
                        .bg(rgb(0xffd052)),
                );
            }
            let mut all = s.melody.notes().iter().chain(s.backing.notes());
            let (low, high) = all
                .by_ref()
                .fold((127, 0), |(a, b), n| (n.pitch.min(a), n.pitch.max(b)));
            for (pattern, color) in [(&s.backing, 0xffac74), (&s.melody, 0x91edd5)] {
                for n in pattern.notes().iter().take(160) {
                    lcd = lcd.child(
                        div()
                            .absolute()
                            .rounded(px(1.))
                            .left(relative(n.start.0 as f32 / length))
                            .top(px(3.
                                + 42. * f32::from(high - n.pitch)
                                    / f32::from((high - low).max(1))))
                            .w(relative(n.duration.0 as f32 / length))
                            .min_w(px(2.))
                            .h(px(3.))
                            .bg(rgb(color)),
                    );
                }
            }
        } else {
            lcd = lcd
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(13.))
                .text_color(rgb(0xfff3dc))
                .child(if toy.job.is_some() {
                    "•  •  •"
                } else {
                    self.tr("toy.pick")
                });
        }
        if let Some(stream) = &toy.preview {
            let tick = stream.elapsed_seconds() * self.timeline.tempo.bpm() / 60.
                * elevate::musical::time::PPQ as f64;
            lcd = lcd.child(
                div()
                    .absolute()
                    .left(relative((tick as f32 / span as f32).min(0.995)))
                    .top_0()
                    .w(px(1.5))
                    .h_full()
                    .bg(rgb(0xfff5dd)),
            );
        }
        let label = pads
            .iter()
            .find(|p| p.0 == toy.feel)
            .map(|p| self.tr(p.2))
            .unwrap_or("");
        div()
            .w_full()
            .rounded(px(19.))
            .border_b(px(5.))
            .border_color(rgb(0xb68131))
            .bg(rgb(0xffd052))
            .text_color(rgb(INK))
            .flex()
            .flex_col()
            .gap(px(7.))
            .p(px(11.))
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(22.))
                            .font_weight(gpui::FontWeight::EXTRA_BOLD)
                            .italic()
                            .child("Hey Toy!")
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(div().rounded_full().size(px(9.)).bg(rgb(
                                if toy.preview.is_some() {
                                    0xff4d21
                                } else {
                                    0xd38d3c
                                },
                            ))),
                    )
                    .when(
                        source_ticks >= two_bars && (pinned || toy.sketch.is_some()),
                        |v| {
                            let key = if pinned {
                                "toy.unpin"
                            } else if source_ticks == two_bars {
                                "toy.extend"
                            } else {
                                "toy.pin"
                            };
                            v.child(
                                self.toy_key(
                                    Edit::Pin,
                                    if pinned { 0x86e5cc } else { 0xfff5df },
                                    pinned,
                                    cx,
                                )
                                .flex_none()
                                .h(px(25.))
                                .px(px(10.))
                                .text_size(px(11.))
                                .child(self.tr(key)),
                            )
                        },
                    )
                    .child(div().flex().gap(px(4.)).children(
                        (0..7).map(|_| div().w(px(3.)).h(px(15.)).rounded(px(2.)).bg(rgb(INK))),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .bg(rgb(INK))
                    .p(px(8.))
                    .rounded(px(10.))
                    .child(
                        row()
                            .justify_between()
                            .text_size(px(11.))
                            .text_color(rgb(0xfdf6e4))
                            .child(div().text_color(rgb(0x91edd5)).child(format!(
                                "{}  /  {:02}",
                                label,
                                toy.take + 1
                            )))
                            .child(format!("{:.0} BPM", self.timeline.tempo.bpm())),
                    )
                    .child(lcd),
            )
            .child(
                row().children(pads.into_iter().enumerate().map(|(i, (feel, face, key))| {
                    self.toy_key(Edit::Pad(feel), colors[i], toy.feel == feel, cx)
                        .h(px(51.))
                        .child(div().text_size(px(16.)).child(face))
                        .child(self.tr(key))
                })),
            )
            .child(
                row()
                    .child(
                        self.toy_key(Edit::Listen, INK, false, cx)
                            .child(self.tr(if busy { "toy.stop" } else { "toy.play" })),
                    )
                    .when(toy.take > 0, |v| {
                        v.child(
                            self.toy_key(Edit::Back, 0xfff5df, false, cx)
                                .flex_none()
                                .w(px(29.))
                                .child("‹"),
                        )
                    })
                    .child(
                        self.toy_key(Edit::Next, 0xfff5df, false, cx)
                            .flex_row()
                            .gap_1()
                            .child(die(toy.take))
                            .child(self.tr("toy.roll")),
                    )
                    .when_some(toy.sketch.as_ref(), |v, _| {
                        v.child(
                            self.toy_key(Edit::Keep, 0xfff5df, false, cx)
                                .child(self.tr("toy.keep")),
                        )
                    }),
            )
            .child(self.toy_sliders(cx))
            .child(
                div().text_size(px(11.)).line_height(px(15.)).child(
                    toy.error
                        .clone()
                        .unwrap_or_else(|| self.tr("toy.hint").into()),
                ),
            )
    }
}

fn die(take: u32) -> Div {
    let pips = [
        0b101010101,
        0b100000001,
        0b101000101,
        0b101101101,
        0b100010001,
        0b000010000,
    ][take as usize % 6];
    div()
        .relative()
        .size(px(15.))
        .rounded(px(4.))
        .bg(rgb(INK))
        .children((0..9).filter(|i| pips & (1 << i) != 0).map(|i| {
            div()
                .absolute()
                .left(px(2.5 + 4. * (i % 3) as f32))
                .top(px(2.5 + 4. * (i / 3) as f32))
                .size(px(2.))
                .rounded_full()
                .bg(rgb(0xfff5df))
        }))
}
