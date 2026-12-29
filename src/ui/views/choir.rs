//! Direct vowel performance surface for the native choir.
use super::synth_control::VoiceControl;
use crate::ui::{DawApp, components::button::pill_button};
use elevate::devices::synth::{RoomKind, SynthEngineKind, choir, param};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, MouseDownEvent, canvas, div, prelude::*, px,
    relative, rgb, rgba,
};

impl DawApp {
    pub(super) fn choir_header(
        &self,
        rack: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let name = &self.synth.params.preset_name;
        let mut bar = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_3()
            .py_2()
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.border))
            .child(
                div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.orange))
                    .child("HAY CHOIR"),
            );
        for (index, label) in choir::NAMES.into_iter().enumerate() {
            bar = bar.child(
                pill_button(ds, label, name == label, ds.orange)
                    .id(("choir-patch", index))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.install_synth_patch(choir::preset(index));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        let saved = self
            .synth_ui
            .user_presets
            .iter()
            .filter(|e| e.params.engine == SynthEngineKind::Choir);
        if saved.clone().next().is_some() {
            let current = saved.clone().position(|e| e.name == *name);
            let label = current.map_or_else(|| "My sounds".to_owned(), |_| name.clone());
            let mut strip = div().flex().items_center().gap_1();
            for (id, delta) in [-1isize, 1].into_iter().enumerate() {
                if delta > 0 {
                    strip = strip.child(div().max_w(px(160.)).truncate().child(label.clone()));
                }
                strip = strip.child(
                    pill_button(ds, if delta < 0 { "◀" } else { "▶" }, false, ds.cyan)
                        .id(("choir-user", id))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let mut bank = this
                                    .synth_ui
                                    .user_presets
                                    .iter()
                                    .filter(|e| e.params.engine == SynthEngineKind::Choir);
                                let len = bank.clone().count() as isize;
                                if len > 0 {
                                    let at = current
                                        .map_or(if delta < 0 { len - 1 } else { 0 }, |i| {
                                            (i as isize + delta).rem_euclid(len)
                                        });
                                    if let Some(p) = bank.nth(at as usize).map(|e| e.params.clone())
                                    {
                                        this.install_synth_patch(p);
                                    }
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            bar = bar.child(strip);
        }
        bar.child(div().flex_1())
            .child(self.render_midi_button(cx))
            .child(self.piano_action(
                "choir-save",
                "Save",
                false,
                ds.cyan,
                cx,
                Self::save_user_synth_preset,
            ))
            .when(!rack, |b| b.child(self.render_window_button(cx)))
    }

    fn vowel_map(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = &self.synth.params;
        let bounds_cell = self.synth_ui.stage_bounds.clone();
        let (x, y) = (p.shape, p.tone);
        let mut pad = div()
            .id("choir-vowel-map")
            .relative()
            .h(px(156.))
            .w_full()
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.arrangement_surface()))
            .border_1()
            .border_color(rgb(ds.border))
            .overflow_hidden()
            .cursor(gpui::CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    this.synth_ui.stage_drag = true;
                    this.update_synth_stage_drag(event.position);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                canvas(move |b, _, _| bounds_cell.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            );
        for i in 1..4 {
            let t = i as f32 * 0.25;
            let ink = rgba((ds.border << 8) | 0x74);
            pad = pad
                .child(
                    div()
                        .absolute()
                        .left(relative(t))
                        .h_full()
                        .w(px(1.))
                        .bg(ink),
                )
                .child(div().absolute().top(relative(t)).w_full().h(px(1.)).bg(ink));
        }
        for (label, front, open, _) in choir::VOWELS {
            let selected = (front - x).hypot(open - y) < 0.115;
            pad = pad.child(
                div()
                    .absolute()
                    .left(relative(front))
                    .top(relative(open))
                    .ml(px(-13.))
                    .mt(px(-12.))
                    .w(px(26.))
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if selected { ds.orange } else { ds.text }))
                    .child(label),
            );
        }
        pad = pad.child(
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .mt(px(-14.))
                .ml(px(-14.))
                .size(px(28.))
                .rounded_full()
                .bg(rgba((ds.orange << 8) | 0x22))
                .border_2()
                .border_color(rgb(ds.orange)),
        );
        div()
            .min_w(px(218.))
            .max_w(px(430.))
            .flex_grow(1.)
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_color(rgb(ds.orange)).child("VOWEL"))
                    .child(div().text_color(rgb(ds.muted)).child(format!(
                        "Front {:.0}%   Open {:.0}%",
                        100. * x,
                        100. * y
                    ))),
            )
            .child(pad)
    }

    pub(super) fn choir_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let base = choir::preset(0);
        let mut row = div()
            .flex()
            .flex_wrap()
            .flex_shrink_0()
            .items_start()
            .gap_3()
            .p_3()
            .text_color(rgb(ds.text))
            .child(self.vowel_map(cx));
        for (title, color, ids) in [
            (
                "ENSEMBLE",
                ds.cyan,
                &[
                    param::OSC_A_LEVEL,
                    param::OSC_A_SPREAD,
                    param::TIME,
                    param::OSC_A_DETUNE,
                ][..],
            ),
            (
                "VOICE",
                ds.orange,
                &[
                    param::BODY,
                    param::FILTER_RES,
                    param::NOISE_LEVEL,
                    choir::NASAL,
                    choir::FIRST_VOICE,
                    choir::CHARACTER,
                ],
            ),
            (
                "EXPRESSION",
                ds.accent,
                &[param::MOTION, param::LFO1_RATE, param::TOUCH, choir::LINK],
            ),
            (
                "PHRASING",
                ds.cyan,
                &[param::ENV1_ATTACK, param::ENV1_RELEASE, choir::SOLO],
            ),
        ] {
            let mut block = div()
                .flex()
                .flex_col()
                .gap_1()
                .child(div().text_color(rgb(color)).child(title));
            for pair in ids.chunks(2) {
                if pair[0] == choir::SOLO {
                    let solo = self.synth.params.get_param(choir::SOLO) >= 0.5;
                    let mut modes = div().flex().pt_2().gap_1();
                    for (label, enabled) in [("Poly", false), ("Solo", true)] {
                        modes = modes.child(
                            pill_button(ds, label, solo == enabled, ds.cyan)
                                .id(("choir-mode", usize::from(enabled)))
                                .w(px(78.))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.set_synth_voice_param(choir::SOLO, f32::from(enabled));
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        );
                    }
                    block = block
                        .child(modes)
                        .child(div().text_color(rgb(ds.muted)).child(if solo {
                            "Overlap to glide"
                        } else {
                            "Hold keys for chords"
                        }));
                    continue;
                }
                let mut group = div().flex().gap_1();
                for &id in pair {
                    let label = choir::LANES
                        .iter()
                        .find(|lane| lane.id == id)
                        .map_or("", |lane| lane.label);
                    let mut knob = VoiceControl::dial(id, label, base.get_param(id), color);
                    knob.width = 86.;
                    group = group.child(self.render_voice_control(knob, cx));
                }
                block = block.child(group);
            }
            row = row.child(block);
        }
        let mut room = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_color(rgb(ds.cyan)).child("TRACT & SPACE"));
        for pair in RoomKind::ALL.chunks(2) {
            let mut buttons = div().flex().gap_1();
            for &kind in pair {
                buttons = buttons.child(
                    pill_button(ds, kind.label(), kind == self.synth.params.room, ds.cyan)
                        .id(("choir-room", kind as usize))
                        .w(px(65.))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.set_synth_room(kind);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            room = room.child(buttons);
        }
        room = room.child(
            div()
                .flex()
                .gap_2()
                .pt_2()
                .child(self.render_voice_control(
                    VoiceControl::dial(
                        choir::PROPAGATION,
                        "Vocal tract",
                        base.get_param(choir::PROPAGATION),
                        ds.orange,
                    ),
                    cx,
                ))
                .child(self.render_voice_control(
                    VoiceControl::dial(param::DISTANCE, "Distance", base.distance, ds.cyan),
                    cx,
                ))
                .child(self.render_voice_control(
                    VoiceControl::dial(param::GAIN, "Output", base.gain, ds.orange),
                    cx,
                )),
        );
        row.child(room)
    }
}
