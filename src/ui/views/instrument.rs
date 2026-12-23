//! SoundFont piano: same compact device hierarchy as Hay Sampler.
use crate::ui::{
    DawApp,
    components::keyboard::{NotePress, midi_keyboard},
};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, px, rgb};
use std::rc::Rc;

impl DawApp {
    pub(in crate::ui) fn render_instrument(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let inst = self.active_panel_instrument();
        if inst.is_some_and(|id| self.is_vst_id(id)) {
            return self.render_vst(cx).into_any_element();
        }
        if inst.is_some_and(|id| self.is_sampler_id(id)) {
            return self.render_sampler(cx).into_any_element();
        }
        if inst.is_some_and(|id| self.is_synth_id(id)) {
            return self.render_synth(cx).into_any_element();
        }
        let press: NotePress = Rc::new(cx.listener(|this, note: &u8, _, cx| {
            this.release_mouse_note();
            this.instrument.set_mouse_note(Some(*note));
            this.note_on(*note);
            cx.notify();
        }));
        div()
            .id("hay-piano")
            .when(
                self.instrument.is_coopiano() && self.instrument_detached(),
                |el| el.h_full(),
            )
            .flex_1()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(11.))
            .bg(rgb(self.ds.bg))
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if !this.instrument_detached() {
                    return;
                }
                this.cursor_fx.on_mouse_move(event.position);
                cx.notify();
                this.update_piano_knob_drag(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.piano_ui.mic_drag.take().is_some() {
                        this.refresh_project_dirty();
                    }
                    this.release_piano_wheel();
                    this.piano_ui.drag = None;
                    this.release_mouse_note();
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.piano_ui.mic_drag.take().is_some() {
                        this.refresh_project_dirty();
                    }
                    this.release_piano_wheel();
                    this.piano_ui.drag = None;
                    this.release_mouse_note();
                    cx.notify();
                }),
            )
            .child(if self.instrument.is_coopiano() {
                self.coopiano_panel(cx, press).into_any_element()
            } else {
                self.soundfont_panel(cx, press).into_any_element()
            })
            .into_any_element()
    }

    fn soundfont_panel(
        &self,
        cx: &mut Context<Self>,
        press: NotePress,
    ) -> impl IntoElement + use<> {
        let keyboard = midi_keyboard(
            self.instrument.layout(),
            &self.ds,
            &|note| self.instrument.held(note),
            press,
        );
        let ds = &self.ds;
        let header = div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_3()
            .px_3()
            .py_2()
            .bg(rgb(ds.panel))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(div().text_color(rgb(ds.accent)).child("HAY PIANO"))
                    .child(
                        div()
                            .text_color(rgb(ds.text))
                            .child(self.instrument.active_name().to_owned()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(self.piano_action(
                        "piano-banks",
                        "Banks",
                        self.piano_ui.banks_open,
                        ds.accent,
                        cx,
                        |this| {
                            this.piano_ui.banks_open = !this.piano_ui.banks_open;
                        },
                    ))
                    .child(self.piano_action(
                        "piano-refresh",
                        "Reload banks",
                        false,
                        ds.muted,
                        cx,
                        |this| {
                            this.instrument.refresh_banks();
                        },
                    ))
                    .child(self.render_window_button(cx)),
            );
        let assigned = self
            .tracks
            .iter()
            .find(|track| track.instrument == Some(self.instrument.id()))
            .map(|track| format!("Track · {}", track.name))
            .unwrap_or_else(|| "No track assigned · use [+]".into());
        let source = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(ds.panel_dark))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap_2()
                    .child(div().text_color(rgb(ds.muted)).child("SOURCE / SOUNDFONT"))
                    .child(
                        div()
                            .text_color(rgb(if self.instrument.loading() {
                                ds.warning
                            } else {
                                ds.muted
                            }))
                            .child(self.instrument.resource_status().to_owned()),
                    ),
            )
            .child(self.render_bank_and_preset_bar(cx))
            .when(self.piano_ui.banks_open, |el| {
                el.child(self.render_bank_pills(cx))
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_3()
                    .child(div().text_color(rgb(ds.cyan)).child(assigned))
                    .child(self.piano_action(
                        "piano-credits",
                        "Credits",
                        self.piano_ui.credits_open,
                        ds.muted,
                        cx,
                        |this| {
                            this.piano_ui.credits_open = !this.piano_ui.credits_open;
                        },
                    )),
            )
            .when(self.piano_ui.credits_open, |el| {
                el.child(
                    div()
                        .text_color(rgb(ds.muted))
                        .child(self.instrument.active_credits().to_owned()),
                )
            });
        let performance = div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .px_3()
            .py_2()
            .border_t_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .child(self.render_midi_button(cx))
                    .child(self.render_midi_learn_button(cx))
                    .child(self.render_record_button(cx))
                    .child(self.render_capture_button(cx)),
            )
            .child(
                div()
                    .text_color(rgb(ds.muted))
                    .child(self.controller_status()),
            )
            .child(
                div()
                    .text_color(rgb(ds.muted))
                    .child(elevate::musical::controller::HINT),
            );
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div()
                    .id("piano-body")
                    .overflow_y_scroll()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(source)
                    .child(self.render_instrument_params(cx))
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_3()
                            .py_2()
                            .text_color(rgb(ds.muted))
                            .child("Drag knobs or scroll · Shift: fine · double-click: reset"),
                    )
                    .child(performance)
                    .child(
                        div()
                            .h(px(135.))
                            .flex_shrink_0()
                            .py_3()
                            .px(px(ds.padding_lg))
                            .flex()
                            .child(keyboard),
                    ),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .px_3()
                    .py_2()
                    .text_color(rgb(ds.muted))
                    .child(self.status_message.clone()),
            )
            .into_any_element()
    }

    pub(in crate::ui) fn render_instrument_placeholder(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .bg(rgb(self.ds.bg))
            .child(div().text_color(rgb(self.ds.muted)).child(format!(
                "{} is in a separate window",
                self.active_instrument_name()
            )))
            .child(self.render_window_button(cx))
    }
}
