use super::chop::Action;
use crate::ui::{DawApp, components::button::pill_button};
use elevate::{
    devices::sampler::{
        chop::{FIRST_KEY, Page},
        *,
    },
    musical::pitch::note_name,
};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, px, rgb, rgba};

impl DawApp {
    pub(super) fn chop_view(
        &self,
        wave: gpui::AnyElement,
        keyboard: gpui::AnyElement,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let ds = &self.ds;
        let p = &self.sampler.params;
        let c = p.chop.unwrap();
        let sliced = c.page == Page::Slice;
        let classic = c.page == Page::Classic;
        let count = p.active_cuts().count() + 1;
        let button = |name: &'static str, on: bool, action: Action| {
            pill_button(ds, name, on, ds.accent).id(name).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.chop_action(action, cx);
                    cx.stop_propagation();
                }),
            )
        };
        let mut bar = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap_1()
            .px_2()
            .py_1()
            .flex_shrink_0()
            .bg(rgb(ds.panel_dark))
            .child(button("Classic", classic, Action::Page(Page::Classic)))
            .child(button(
                "1-Shot",
                c.page == Page::Shot,
                Action::Page(Page::Shot),
            ))
            .child(button("Slice", sliced, Action::Page(Page::Slice)))
            .child(div().mx_1().w(px(1.)).h(px(16.)).bg(rgb(ds.border)));
        if classic {
            bar = bar.child(button("Loop", p.looped, Action::Loop));
        } else {
            bar = bar
                .child(button("Trigger", !c.gate, Action::Gate(false)))
                .child(button("Gate", c.gate, Action::Gate(true)));
        }
        bar = bar
            .child(button("Snap", c.snap, Action::Snap))
            .child(button("Reverse", p.reverse, Action::Reverse))
            .child(button("Full range", false, Action::Full));
        if sliced {
            bar = bar
                .child(div().pl_2().text_color(rgb(ds.muted)).child("CUT BY"))
                .child(button("Transients", false, Action::Hits))
                .child(button("1 beat", false, Action::Beats(1.)))
                .child(button("½ beat", false, Action::Beats(0.5)))
                .child(button("¼ beat", false, Action::Beats(0.25)))
                .child(div().px_1().text_color(rgb(ds.muted)).child("REGIONS"));
            for (name, n) in [("4", 4), ("8", 8), ("16", 16), ("32", 32)] {
                bar = bar.child(button(name, false, Action::Regions(n)));
            }
            bar = bar.child(button("Clear cuts", false, Action::Clear)).child(
                div().pl_2().text_color(rgb(ds.cyan)).child(format!(
                    "{} slices  ·  C3 – {}",
                    count,
                    note_name(FIRST_KEY + count as u8 - 1)
                )),
            );
        }
        let mut body = div()
            .id("hay-chop-body")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .child(bar)
            .child(self.candidate_view(sliced, cx))
            .child(div().flex().flex_shrink_0().h(px(182.)).child(wave));
        if sliced {
            let mut pads = div().flex().flex_shrink_0().px_2().py_1().gap_1();
            for i in 0..count {
                let note = FIRST_KEY + i as u8;
                let color = if i % 2 == 0 { ds.cyan } else { ds.accent };
                let active = self.sampler.held(note);
                let selected = i == self.sampler_ui.drums.pad.min(count - 1);
                pads = pads.child(
                    div()
                        .id(("hay-chop-key", i))
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .cursor_pointer()
                        .border_t_2()
                        .border_color(rgb(color))
                        .bg(rgba(
                            (color << 8)
                                | if active {
                                    0x90
                                } else if selected {
                                    0x58
                                } else {
                                    0x20
                                },
                        ))
                        .hover(move |d| d.bg(rgba((color << 8) | 0x50)))
                        .text_color(rgb(ds.text))
                        .py_1()
                        .flex()
                        .justify_center()
                        .child(format!("{}  {}", i + 1, note_name(note)))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.play_chop(i);
                                cx.notify();
                                cx.stop_propagation();
                            }),
                        ),
                );
            }
            body = body.child(pads);
        }
        let hint = if sliced {
            "Click to play · Double-click to cut · Drag a marker · Right-click to remove · Wheel to zoom"
        } else if classic {
            "Hold to play · Release to fade · Play chords · Loop repeats while held"
        } else if c.gate {
            "Hold to play · Release to fade · Next hit replaces the last"
        } else {
            "Tap once to play to the end · Next hit replaces the last, even on the same key"
        };
        let mut controls = vec![START, END];
        if classic && p.looped {
            controls.extend([LOOP_START, LOOP_END, LOOP_XFADE]);
        }
        if classic {
            controls.push(ROOT);
        }
        controls.extend([TUNE, ATTACK, RELEASE, GAIN, PAN]);
        body.child(
            div()
                .flex()
                .flex_shrink_0()
                .flex_wrap()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .bg(rgb(ds.panel))
                .children(
                    controls
                        .into_iter()
                        .map(|id| self.sample_knob(id, cx).into_any_element()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(170.))
                        .px_2()
                        .text_color(rgb(ds.muted))
                        .child(hint),
                ),
        )
        .child(
            div()
                .h(px(113.))
                .flex_shrink_0()
                .px_2()
                .py_1()
                .flex()
                .child(keyboard),
        )
    }
}
