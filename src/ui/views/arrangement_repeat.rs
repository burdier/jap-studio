//! All-track time repeat dialog, shared by clip spans and the Arrangement region tool.
use crate::ui::{
    DawApp,
    components::{
        button::choice_button,
        modal::{ModalClose, modal_backdrop},
    },
    timeline::repeat::{MAX_COPIES, Pace, Repeat},
};
use elevate::musical::time::{PPQ, Tick};
use gpui::{
    Context, Div, KeyDownEvent, MouseButton,
    component::{
        Sizable,
        button::{Button, ButtonVariants},
        tooltip::Tooltip,
    },
    div,
    prelude::*,
    px, relative, rgb, rgba,
};
use std::rc::Rc;

impl DawApp {
    pub(super) fn selection_overlay(&self, cx: &mut Context<Self>) -> Option<Div> {
        let range = self.timeline.settled_selection()?;
        let (first, scale, width) = self.timeline.navigation_view();
        let ds = &self.ds;
        let (start, end) = crate::ui::timeline::loop_beats(range);
        let left = ((start - first) * scale).max(0.);
        let right = ((end - first) * scale).min(width);
        if right <= left || width < 148. {
            return None;
        }
        let show_range = width >= 300.;
        let bar_w = if show_range { 266. } else { 144. };
        let x = ((left + right) * 0.5 - bar_w * 0.5).clamp(2., width - bar_w - 2.);
        let looping = self.loop_matches_selection(range);
        let label = |t| self.timeline.meter.position_label(Tick(t));
        let range_text = format!("{} – {}", label(range.0), label(range.1));
        let loop_btn = choice_button(ds, "↻ Loop", looping, ds.cyan)
            .id("selection-loop")
            .tooltip(|w, cx| Tooltip::new("Loop · Ctrl+L").build(w, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.toggle_loop_from_selection();
                    window.focus(&this.focus_handle, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            );
        Some(
            div()
                .absolute()
                .bottom(px(6.))
                .left(px(ds.track_header_width + 8. + x as f32))
                .w(px(bar_w as f32))
                .h(px(31.))
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(4.))
                .px(px(5.))
                .rounded(px(10.))
                .bg(rgb(ds.panel_dark))
                .border_1()
                .border_color(rgba((ds.accent << 8) | 0x98))
                .shadow(vec![
                    gpui::BoxShadow::new(px(0.), px(2.), rgba(0x00000031).into())
                        .blur_radius(px(6.)),
                ])
                .when(show_range, |row| {
                    row.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pl(px(4.))
                            .truncate()
                            .text_size(px(11.))
                            .text_color(rgb(ds.text))
                            .child(range_text),
                    )
                })
                .child(loop_btn)
                .child(self.repeat_button(true, cx)),
        )
    }

    pub(super) fn repeat_button(&self, floating: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let enabled = self.timeline.active_region_ticks().is_some();
        let label = if !floating
            && ds.track_header_width
                < if self.timeline.focused_audio.is_some() {
                    246.
                } else {
                    192.
                } {
            "×N"
        } else {
            self.tr("repeat.button")
        };
        let tip = self.tr(if enabled {
            "repeat.title"
        } else {
            "repeat.select"
        });
        choice_button(ds, label, enabled, ds.accent)
            .id("repeat-arrangement")
            .tooltip(move |w, cx| Tooltip::new(tip).build(w, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if let Some(range) = this.timeline.active_region_ticks() {
                        this.timeline.end_clip_drag();
                        this.timeline.repeat = Some(Repeat::new(range));
                        window.focus(&this.focus_handle, cx);
                    } else {
                        this.status_message = this.tr("repeat.select").into();
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }

    pub(in crate::ui) fn repeat_key(
        &mut self,
        event: &KeyDownEvent,
        cx: &mut Context<Self>,
    ) -> bool {
        let hint = self.tr("repeat.hint");
        let Some(r) = self.timeline.repeat.as_mut() else {
            return false;
        };
        let key = event.keystroke.key.as_str();
        match key {
            "escape" => self.timeline.repeat = None,
            "enter" => self.apply_repeat(),
            "up" | "down" | "+" | "-" => {
                r.count = if matches!(key, "up" | "+") {
                    (r.count + 1).min(MAX_COPIES)
                } else {
                    r.count.saturating_sub(1).max(1)
                };
                r.typing = false;
                r.error = None;
            }
            "backspace" | "delete" => {
                r.count /= 10;
                r.typing = true;
                r.error = None;
            }
            _ if key.len() == 1 && key.as_bytes()[0].is_ascii_digit() => {
                let digit = u16::from(key.as_bytes()[0] - b'0');
                let next = if r.typing {
                    r.count * 10 + digit
                } else {
                    digit
                };
                if next <= MAX_COPIES {
                    r.count = next;
                    r.error = None;
                } else {
                    r.count = 0;
                    r.error = Some(hint.into());
                }
                r.typing = true;
            }
            _ => {}
        }
        cx.stop_propagation();
        cx.notify();
        true
    }

    pub(in crate::ui) fn render_repeat(&self, cx: &mut Context<Self>) -> Option<Div> {
        let r = self.timeline.repeat.as_ref()?;
        let ds = &self.ds;
        let close: ModalClose = Rc::new(cx.listener(|this, _, _, cx| {
            this.timeline.repeat = None;
            cx.stop_propagation();
            cx.notify();
        }));
        let (start, end) = r.range;
        let label = |tick| self.timeline.meter.position_label(Tick(tick));
        let mut preview = div()
            .relative()
            .h(px(46.))
            .w_full()
            .bg(rgb(ds.panel_hover))
            .rounded(px(5.))
            .overflow_hidden();
        let mut extra = 0.;
        if let Ok(edges) = r.edges() {
            let total = (*edges.last().unwrap() - start) as f32;
            extra = (*edges.last().unwrap() - end) as f64 / PPQ as f64;
            for (i, (a, b)) in std::iter::once(start)
                .chain(edges.iter().copied())
                .zip(edges.iter().copied())
                .enumerate()
            {
                let color = if i == 0 { ds.muted } else { ds.accent };
                preview = preview.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .bottom(px(6.))
                        .left(relative((a - start) as f32 / total))
                        .w(relative((b - a).min(end - start) as f32 / total))
                        .border_l_2()
                        .border_color(rgb(color))
                        .bg(rgba((color << 8) | 0x36)),
                );
            }
        }
        let controls = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(self.tr("repeat.count")))
            .child(
                Button::new("repeat-minus")
                    .small()
                    .label("−")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(r) = &mut this.timeline.repeat {
                            r.count = r.count.saturating_sub(1).max(1);
                            r.typing = false;
                            r.error = None;
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .w(px(53.))
                    .py_1()
                    .text_center()
                    .rounded(px(4.))
                    .border_1()
                    .border_color(rgb(ds.accent))
                    .child(r.count.to_string()),
            )
            .child(
                Button::new("repeat-plus")
                    .small()
                    .label("+")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(r) = &mut this.timeline.repeat {
                            r.count = (r.count + 1).min(MAX_COPIES);
                            r.typing = false;
                            r.error = None;
                        }
                        cx.notify();
                    })),
            );
        let modes = div().flex().gap_2().children(
            [
                (Pace::Even, "repeat.even"),
                (Pace::Faster, "repeat.faster"),
                (Pace::Slower, "repeat.slower"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (pace, key))| {
                choice_button(ds, self.tr(key), r.pace == pace, ds.accent)
                    .flex_1()
                    .py_2()
                    .id(("repeat-pace", i))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(r) = &mut this.timeline.repeat {
                                r.pace = pace;
                                r.typing = false;
                                r.error = None;
                            }
                            cx.notify();
                        }),
                    )
            }),
        );
        let depth = div()
            .flex()
            .items_center()
            .gap_2()
            .child(div().flex_1().child(self.tr("repeat.depth")))
            .children([2, 4, 8].into_iter().enumerate().map(|(i, factor)| {
                let label = if r.pace == Pace::Faster {
                    format!("1/{factor}×")
                } else {
                    format!("{factor}×")
                };
                choice_button(ds, label, r.factor == factor, ds.accent)
                    .id(("repeat-factor", i))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Some(r) = &mut this.timeline.repeat {
                                r.factor = factor;
                                r.typing = false;
                                r.error = None;
                            }
                            cx.notify();
                        }),
                    )
            }));
        let card = div()
            .w(px(404.))
            .max_w(relative(0.94))
            .rounded(px(ds.radius_lg))
            .border_1()
            .border_color(rgb(ds.border))
            .p_4()
            .bg(rgb(ds.panel_dark))
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(div().text_lg().child(self.tr("repeat.title")))
            .child(div().text_xs().text_color(rgb(ds.muted)).child(format!(
                "{} – {}    ·    {} + {}    ·    +{extra:.2} {}",
                label(start),
                label(end),
                self.tr("repeat.original"),
                r.count,
                self.tr("repeat.beats")
            )))
            .child(preview)
            .child(controls)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr("repeat.hint")),
            )
            .child(modes)
            .when(r.pace != Pace::Even && r.count > 1, |c| c.child(depth))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child(self.tr(if r.count < 2 {
                        "repeat.full"
                    } else {
                        "repeat.note"
                    })),
            )
            .when_some(r.error.clone(), |c, e| {
                c.child(div().text_xs().text_color(rgb(ds.warning)).child(e))
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap_2()
                    .mt_1()
                    .child(
                        Button::new("repeat-cancel")
                            .small()
                            .ghost()
                            .label(self.tr("repeat.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.timeline.repeat = None;
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("repeat-apply")
                            .small()
                            .primary()
                            .label(self.tr("repeat.apply"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.apply_repeat();
                                cx.notify();
                            })),
                    ),
            );
        Some(modal_backdrop(0x05070bb0, close, card))
    }
}
