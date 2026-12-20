//! Performance module. Opening the inspector never edits the clip.
use crate::ui::{
    DawApp, DesignSystem,
    components::{slider::slider_bar, tree::TreeStyle},
    piano_roll::{RollAction, accent::Edit, geometry::Grid},
};
use elevate::musical::{
    clip::MidiClip,
    flujo::{Control, Flujo},
    motion::Field,
    time::PPQ,
};
use gpui::{
    ContentMask, Context, Div, ElementId, FontWeight, IntoElement, MouseButton, MouseUpEvent,
    PathBuilder, Window, component::tooltip::Tooltip, div, point, prelude::*, px, rgb, rgba,
};
use std::rc::Rc;

impl DawApp {
    pub(super) fn flujo_panel(&self, clip: &MidiClip, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let f = clip.motion.flujo;
        let row = || div().flex().items_center().gap_1().w_full();
        let button = |label: &'static str, active, edit, cx: &mut Context<Self>| {
            self.roll_button(label, active, RollAction::Flujo(edit), cx)
                .h(px(22.))
        };
        let help = |message: &'static str| {
            div()
                .text_size(px(ds.caption()))
                .text_color(rgb(ds.muted))
                .child(self.tr(message))
        };
        let key = |tint, label: &'static str| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(ds.caption()))
                .text_color(rgb(ds.text))
                .child(div().w(px(15.)).h(px(3.)).rounded(px(2.)).bg(rgb(tint)))
                .child(label)
        };
        let card = || {
            div()
                .rounded(px(7.))
                .border_1()
                .border_color(rgb(ds.border))
                .bg(rgb(ds.panel))
                .p(px(8.))
                .flex()
                .flex_col()
                .gap(px(5.))
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .w_full()
            .min_w_0()
            .child(
                row()
                    .child(button(
                        if f.enabled {
                            "Flujo 14"
                        } else {
                            self.tr("flow.apply")
                        },
                        f.enabled && !clip.motion.original,
                        Edit::Engine(true),
                        cx,
                    ))
                    .child(button(
                        self.tr("flow.classic"),
                        !f.enabled && !clip.motion.original,
                        Edit::Engine(false),
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        self.tr("piano_roll.original"),
                        clip.motion.original,
                        Edit::Original,
                        cx,
                    )),
            );
        if clip.props.locked {
            panel = panel.child(help("piano_roll.accent_locked"));
        }
        if clip.motion.original {
            panel = panel.child(help("flow.bypassed"));
        }
        if f.enabled {
            panel = panel.child(
                card()
                    .child(self.flow_slider(clip, Control::Mix, cx))
                    .child(self.flow_slider(clip, Control::Direction, cx))
                    .child(self.flow_slider(clip, Control::Freedom, cx))
                    .child(
                        row()
                            .flex_wrap()
                            .child(key(ds.accent, self.tr("piano_roll.original")))
                            .child(div().w(px(5.)))
                            .child(key(ds.cyan, "Flujo 14"))
                            .child(div().flex_1())
                            .child(
                                button(
                                    self.tr("flow.band"),
                                    self.piano_roll.show_band,
                                    Edit::Band,
                                    cx,
                                )
                                .id("flujo-margin")
                                .tooltip({
                                    let hint = self.tr("flow.band_hint");
                                    move |w, cx| Tooltip::new(hint).build(w, cx)
                                }),
                            ),
                    )
                    .child(
                        row()
                            .when(f.freedom > 0, |el| {
                                el.child(
                                    self.roll_button(
                                        format!(
                                            "{} {}",
                                            self.tr("flow.take"),
                                            u16::from(f.take) + 1
                                        ),
                                        false,
                                        RollAction::Flujo(Edit::NewTake),
                                        cx,
                                    )
                                    .id("flow-take")
                                    .tooltip({
                                        let hint = self.tr("flow.take_hint");
                                        move |w, cx| Tooltip::new(hint).build(w, cx)
                                    }),
                                )
                            })
                            .when(f.freedom == 0, |el| el.child(help("flow.take_start")))
                            .child(div().flex_1())
                            .child(button(self.tr("flow.reset"), false, Edit::Reset, cx)),
                    ),
            );
        } else {
            panel = panel.child(card().child(help("flow.start")));
        }
        panel
            .child(
                card()
                    .child(
                        div()
                            .text_size(px(ds.caption()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child(self.tr("flow.details")),
                    )
                    .children(
                        Field::ALL
                            .into_iter()
                            .map(|field| self.flow_slider(clip, Control::Part(field), cx)),
                    ),
            )
            .when(f.enabled, |v| {
                v.child(help(if self.piano_roll.show_band {
                    "flow.band_hint"
                } else {
                    "flow.restore_hint"
                }))
            })
    }

    fn flow_slider(
        &self,
        clip: &MidiClip,
        control: Control,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let id = clip.id;
        let f = clip.motion.flujo;
        let (title, help, tint, idx) = match control {
            Control::Part(Field::Global) => ("flow.phrase", "piano_roll.global_hint", ds.accent, 0),
            Control::Part(Field::Balance) => ("flow.balance", "flow.balance_hint", ds.cyan, 1),
            Control::Part(Field::Local) => ("flow.accents", "piano_roll.local_hint", ds.pink, 2),
            Control::Part(Field::Chord) => ("flow.chords", "flow.chords_hint", ds.success, 3),
            Control::Mix => ("flow.mix", "flow.mix_hint", ds.accent, 4),
            Control::Direction => ("flow.direction", "flow.direction_hint", ds.cyan, 5),
            Control::Freedom => ("flow.freedom", "flow.freedom_hint", ds.success, 6),
        };
        let (amount, active) = if let Control::Part(field) = control {
            let a = clip.amount(field);
            (a.percent(), a.active())
        } else {
            (f.value(control), true)
        };
        let tint = if clip.motion.original || !active {
            ds.muted
        } else {
            tint
        };
        let set = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
            let value = (fraction * 100.).round() as u8;
            if let Err(err) = this.change_flow_control(id, control, value, true) {
                this.piano_roll.hint = err;
            }
            cx.notify();
        }));
        let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            let value = if f.enabled {
                Flujo::default().value(control)
            } else {
                0
            };
            if let Err(err) = this.change_flow_control(id, control, value, false) {
                this.piano_roll.hint = err;
            }
            cx.notify();
        }));
        let label = self.tr(title);
        let tip = self.tr(help);
        let value = if control == Control::Direction {
            let depth = (i16::from(amount) - 50) * 2;
            let name = self.tr(if depth < 0 {
                "flow.reverse"
            } else if depth > 0 {
                "flow.follow"
            } else {
                "flow.level"
            });
            if depth == 0 {
                name.to_owned()
            } else {
                format!("{name} {}", depth.abs())
            }
        } else if amount > 0 && !active {
            "—".to_owned()
        } else {
            format!("{amount}%")
        };
        let finish = |this: &mut Self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            if this.piano_roll.accent_drag.is_some() {
                this.finish_dynamics();
                cx.notify();
            }
        };
        div()
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(21.))
            .w_full()
            .text_size(px(ds.caption()))
            .id(("flow-control", idx as usize))
            .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
            .child(
                div()
                    .w(px(95.))
                    .flex_shrink_0()
                    .truncate()
                    .text_color(rgb(if active { ds.text } else { ds.muted }))
                    .child(label)
                    .when_some(
                        if let Control::Part(field) = control {
                            Some(field)
                        } else {
                            None
                        },
                        |el, field| {
                            el.cursor_pointer().on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, window, cx| {
                                    this.apply_roll_action(
                                        RollAction::Flujo(Edit::Toggle(field)),
                                        window,
                                        cx,
                                    );
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                        },
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(64.))
                    .on_mouse_up(MouseButton::Left, cx.listener(finish))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(finish))
                    .child(slider_bar(
                        TreeStyle::from(ds),
                        tint,
                        ElementId::from((
                            "flow-slider",
                            id.value() as usize ^ ((idx as usize) << 24),
                        )),
                        f32::from(amount) / 100.,
                        set,
                        reset,
                    )),
            )
            .child(
                div()
                    .w(px(if control == Control::Direction {
                        82.
                    } else {
                        39.
                    }))
                    .text_right()
                    .text_color(rgb(tint))
                    .child(value),
            )
    }
}

pub(super) fn paint_preview(
    grid: &Grid,
    ds: &DesignSystem,
    clip: &MidiClip,
    band: bool,
    window: &mut Window,
) {
    if !clip.dynamics_active() || grid.pixels_per_beat <= 0. {
        return;
    }
    let ppq = PPQ as f64;
    let last = grid.first_beat + f64::from(f32::from(grid.notes.size.width) / grid.pixels_per_beat);
    let ticks = (grid.first_beat * ppq).floor() as i64..(last * ppq).ceil() as i64;
    let h = (f32::from(grid.velocity.size.height) - 16.).max(0.);
    window.with_content_mask(
        Some(ContentMask {
            bounds: grid.velocity,
        }),
        |window| {
            let y = |v: f32| grid.velocity.bottom() - px(h * v.clamp(1., 127.) / 127.);
            if !clip.motion.flujo.enabled {
                clip.visit_performance(ticks, |_, note, v| {
                    let x = grid.x(note.start.0 as f64 / ppq) + px(14.);
                    super::grid_background::rectangle(
                        window,
                        x,
                        y(v as f32) - px(1.),
                        6.,
                        2.,
                        (ds.cyan << 8) | 0xff,
                    );
                });
                return;
            }
            let notes = clip.notes();
            let first = notes.partition_point(|n| n.start.0 < ticks.start);
            let end = notes.partition_point(|n| n.start.0 < ticks.end);
            let mut points = Vec::<(i64, f32, f32, f32, f32)>::new();
            let mut heads = Vec::new();
            clip.visit_flujo(first..end, |i, r| {
                if r.margin == 0 && clip.muted_notes.contains(&notes[i].id) {
                    return;
                }
                let tick = notes[i].start.0;
                if points.last().is_none_or(|a| a.0 != tick) {
                    points.push((tick, 0., 0., 0., 0.));
                }
                let a = points.last_mut().unwrap();
                a.1 += r.center as f32;
                a.2 += r.margin as f32;
                a.3 += r.velocity as f32;
                a.4 += 1.;
                heads.push((tick, r.velocity));
            });
            let x = |tick: i64| grid.x(tick as f64 / ppq) + px(9.);
            let mut line = PathBuilder::stroke(px(1.8));
            let mut area = PathBuilder::fill();
            for (i, &(t, sum, width, level, count)) in points.iter().enumerate() {
                let p = point(x(t), y(level / count));
                let upper = point(x(t), y((sum + width) / count));
                if i == 0 {
                    area.move_to(upper);
                    line.move_to(p);
                } else {
                    area.line_to(upper);
                    line.line_to(p);
                }
            }
            if band && points.len() > 1 {
                for &(t, sum, width, _, count) in points.iter().rev() {
                    area.line_to(point(x(t), y((sum - width) / count)));
                }
                area.close();
                if let Ok(path) = area.build() {
                    window.paint_path(path, rgba((ds.cyan << 8) | 0x36));
                }
            } else if band && let Some(&(t, sum, width, _, count)) = points.first() {
                let top = y((sum + width) / count);
                super::grid_background::rectangle(
                    window,
                    x(t) - px(6.),
                    top,
                    12.,
                    f32::from(y((sum - width) / count) - top),
                    (ds.cyan << 8) | 0x40,
                );
            }
            if points.len() > 1
                && let Ok(path) = line.build()
            {
                window.paint_path(path, rgba((ds.cyan << 8) | 0xff));
            }
            for (t, v) in heads {
                super::grid_background::rectangle(
                    window,
                    x(t) - px(2.),
                    y(v as f32) - px(2.),
                    4.,
                    4.,
                    (ds.cyan << 8) | 0xff,
                );
            }
        },
    );
}
