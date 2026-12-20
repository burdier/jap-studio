//! Always accessible in the shared MIDI, score, and detached roll header.
use crate::ui::{
    DawApp, DesignSystem,
    components::{button::choice_button, slider::slider_bar, tree::TreeStyle},
    piano_roll::geometry::Grid,
};
use elevate::musical::{
    clip::MidiClip,
    motion::{Amount, Field},
    time::PPQ,
};
use gpui::{
    ContentMask, Context, ElementId, IntoElement, MouseButton, MouseUpEvent, Window,
    component::tooltip::Tooltip, div, prelude::*, px, rgb,
};
use std::rc::Rc;

impl DawApp {
    pub(super) fn dynamics_strip(
        &self,
        clip: &MidiClip,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let id = clip.id;
        let hint = self.tr(if clip.props.locked {
            "piano_roll.accent_locked"
        } else {
            "piano_roll.original_hint"
        });
        div()
            .id("roll-dynamics")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(30.))
            .overflow_x_scroll()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.border))
            .when(clip.props.locked, |v| v.opacity(0.55))
            .child(
                choice_button(
                    ds,
                    self.tr("piano_roll.original"),
                    clip.motion.original,
                    ds.orange,
                )
                .id("roll-dry")
                .flex_shrink_0()
                .h(px(21.))
                .tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = this.toggle_original(id) {
                            this.piano_roll.hint = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .children(
                Field::ALL
                    .into_iter()
                    .map(|field| self.dynamics_fader(clip, field, cx)),
            )
    }

    fn dynamics_fader(
        &self,
        clip: &MidiClip,
        field: Field,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let id = clip.id;
        let setting = clip.amount(field);
        let amount = setting.percent();
        let (label, detail, tint) = match field {
            Field::Global => ("piano_roll.global", "piano_roll.global_hint", ds.accent),
            Field::Balance => ("piano_roll.balance", "piano_roll.balance_hint", ds.orange),
            Field::Local => ("piano_roll.local", "piano_roll.local_hint", ds.pink),
            Field::Chord => ("piano_roll.accent", "piano_roll.accent_hint", ds.cyan),
        };
        let active = setting.active() && !clip.motion.original;
        let color = if active { tint } else { ds.muted };
        let hint = if clip.props.locked {
            self.tr("piano_roll.accent_locked").to_owned()
        } else if field == Field::Chord {
            self.tr(detail).to_owned()
        } else {
            format!("{} {}", self.tr(detail), self.tr("piano_roll.fader_hint"))
        };
        let set = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
            let value = Amount::new((fraction * 100.).round() as u8);
            if let Err(e) = this.change_dynamics(id, field, value, true) {
                this.piano_roll.hint = e;
            }
            cx.notify();
        }));
        let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            if let Err(e) = this.change_dynamics(id, field, Amount::default(), false) {
                this.piano_roll.hint = e;
            }
            cx.notify();
        }));
        let finish = |this: &mut Self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            if this.piano_roll.accent_drag.is_some() {
                this.finish_dynamics();
                cx.notify();
            }
        };
        div()
            .id(("roll-field", field as usize))
            .flex()
            .flex_1()
            .min_w(px(210.))
            .max_w(px(338.))
            .items_center()
            .gap(px(6.))
            .pl_2()
            .border_l_1()
            .border_color(rgb(ds.border))
            .tooltip(move |w, cx| Tooltip::new(hint.clone()).build(w, cx))
            .child(
                choice_button(
                    ds,
                    format!("{} · {}", field.letter(), self.tr(label)),
                    active,
                    tint,
                )
                .flex_shrink_0()
                .h(px(21.))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Err(e) = this.change_dynamics(id, field, setting.toggled(), false) {
                            this.piano_roll.hint = e;
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(60.))
                    .on_mouse_up(MouseButton::Left, cx.listener(finish))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(finish))
                    .child(slider_bar(
                        TreeStyle::from(ds),
                        color,
                        ElementId::from((field.command(), id.value() as usize)),
                        f32::from(amount) / 100.,
                        set,
                        reset,
                    )),
            )
            .child(
                div()
                    .w(px(34.))
                    .flex_shrink_0()
                    .text_size(px(ds.caption()))
                    .text_color(rgb(color))
                    .child(format!("{amount:>3}%")),
            )
    }
}

/// Show sounding levels next to the editable source velocity stems, never in CC lanes.
pub(super) fn paint_preview(grid: &Grid, ds: &DesignSystem, clip: &MidiClip, window: &mut Window) {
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
            clip.visit_performance(ticks, |_, note, value| {
                if value == note.velocity {
                    return;
                }
                let x = grid.x(note.start.0 as f64 / ppq) + px(14.);
                let y = grid.velocity.bottom() - px(h * f32::from(value) / 127.);
                super::grid_background::rectangle(
                    window,
                    x,
                    y - px(1.),
                    6.,
                    2.,
                    (ds.cyan << 8) | 0xff,
                );
            });
        },
    );
}
