//! Always accessible in the shared MIDI, score, and detached roll header.
use crate::ui::{
    DawApp, DesignSystem,
    components::{button::choice_button, slider::slider_bar, tree::TreeStyle},
    piano_roll::geometry::Grid,
};
use elevate::musical::{chord_accent::ChordAccent, clip::MidiClip, time::PPQ};
use gpui::{
    ContentMask, Context, ElementId, IntoElement, MouseButton, MouseUpEvent, Window,
    component::tooltip::Tooltip, div, prelude::*, px, rgb,
};
use std::rc::Rc;

impl DawApp {
    pub(super) fn chord_accent_fader(
        &self,
        clip: &MidiClip,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let id = clip.id;
        let setting = clip.chord_accent;
        let amount = setting.percent();
        let locked = clip.props.locked;
        let color = if setting.active() { ds.cyan } else { ds.muted };
        let hint = self.tr(if locked {
            "piano_roll.accent_locked"
        } else {
            "piano_roll.accent_hint"
        });
        let set = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
            let value = ChordAccent::new((fraction * 100.).round() as u8);
            if let Err(e) = this.change_chord_accent(id, value, true) {
                this.piano_roll.hint = e;
            }
            cx.notify();
        }));
        let reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            if let Err(e) = this.change_chord_accent(id, ChordAccent::default(), false) {
                this.piano_roll.hint = e;
            }
            cx.notify();
        }));
        let finish = |this: &mut Self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            if this.piano_roll.accent_drag.is_some() {
                this.finish_chord_accent();
                cx.notify();
            }
        };
        div()
            .id("roll-chord-accent")
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(6.))
            .mr_2()
            .when(locked, |v| v.opacity(0.55))
            .tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
            .child(
                choice_button(ds, self.tr("piano_roll.accent"), setting.active(), ds.cyan)
                    .h(px(21.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) = this.change_chord_accent(id, setting.toggled(), false) {
                                this.piano_roll.hint = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .w(px(106.))
                    .on_mouse_up(MouseButton::Left, cx.listener(finish))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(finish))
                    .child(slider_bar(
                        TreeStyle::from(ds),
                        color,
                        ElementId::from(("roll-accent", id.value() as usize)),
                        f32::from(amount) / 100.,
                        set,
                        reset,
                    )),
            )
            .child(
                div()
                    .w(px(34.))
                    .text_size(px(ds.caption()))
                    .text_color(rgb(color))
                    .child(format!("{amount:>3}%")),
            )
    }
}

/// Show sounding levels next to the editable source velocity stems, never in CC lanes.
pub(super) fn paint_preview(grid: &Grid, ds: &DesignSystem, clip: &MidiClip, window: &mut Window) {
    if !clip.chord_accent.active() || grid.pixels_per_beat <= 0. {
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
            clip.visit_chord_accents(ticks, |_, note, value| {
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
