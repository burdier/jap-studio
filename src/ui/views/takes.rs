use crate::ui::{DawApp, components::button::pill_button};
use gpui::{Context, Div, MouseButton, component::tooltip::Tooltip, div, prelude::*, px, rgb};
impl DawApp {
    pub(super) fn render_take_strip(&self, cx: &mut Context<Self>) -> Option<Div> {
        let ds = &self.ds;
        if self.is_any_recording() {
            let recording_takes = self.audio_loop.is_some()
                && !self.punch_in_out
                && (self.is_audio_recording() || self.midi_capture.recording_takes());
            return recording_takes.then(|| {
                div()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .bg(rgb(ds.panel_dark))
                    .text_color(rgb(ds.danger))
                    .text_size(px(11.))
                    .child(self.tr("takes.recording"))
            });
        }
        let target = self.timeline.take_target(self.cursor_row)?;
        let current = target.stack.index(target.trim);
        let count = target.stack.count();
        let mut bar = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap_1()
            .overflow_hidden()
            .px_2()
            .py_1()
            .bg(rgb(ds.panel_dark))
            .text_size(px(11.))
            .text_color(rgb(ds.text))
            .child(format!(
                "{}  {}/{}",
                self.tr("takes.label"),
                current + 1,
                count
            ));
        let add = |bar: Div, i: usize| {
            let partial = target.stack.start(i) < 0.
                || target.stack.start(i + 1) > target.stack.length + 1e-7;
            let label = format!("{}{}", i + 1, if partial { "*" } else { "" });
            let enabled = target.window(i).is_some();
            bar.child(
                pill_button(ds, &label, i == current, ds.cyan)
                    .id(("take", i))
                    .when(!enabled && current != i, |el| el.opacity(0.4))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(now) = s.timeline.take_target(s.cursor_row)
                                && now.id == target.id
                                && s.timeline.choose_take(now, i)
                            {
                                s.sync_midi_focus();
                                s.publish_clip_edit();
                                s.commit_history_now("Choose take");
                                s.refresh_project_dirty();
                                s.status_message =
                                    format!("{}  {}/{}", s.tr("takes.label"), i + 1, count);
                                cx.notify();
                            }
                        }),
                    ),
            )
        };
        let start = current.saturating_sub(4).min(count.saturating_sub(9));
        if start > 0 {
            bar = add(bar, 0).child("…");
        }
        for i in start..(start + 9).min(count) {
            bar = add(bar, i);
        }
        if start + 9 < count {
            bar = add(bar.child("…"), count - 1);
        }
        let hint = self.tr("takes.drag");
        let selecting = self.timeline.region_tool;
        let part = target.part();
        let bar = bar
            .child(
                pill_button(ds, self.tr("takes.select"), selecting, ds.cyan)
                    .id("take-select-range")
                    .tooltip(move |w, cx| Tooltip::new(hint).build(w, cx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |s, _, _, cx| {
                            cx.stop_propagation();
                            s.toggle_region_tool();
                            if s.timeline.region_tool {
                                s.status_message = hint.into();
                            }
                            cx.notify();
                        }),
                    ),
            )
            .when(part, |bar| {
                bar.child(
                    pill_button(ds, self.tr("takes.entire"), false, ds.cyan)
                        .id("take-entire-clip")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |s, _, _, cx| {
                                cx.stop_propagation();
                                s.timeline.select_whole_take(target);
                                if s.timeline.region_tool {
                                    s.toggle_region_tool();
                                }
                                s.status_message = s.tr("takes.whole").into();
                                cx.notify();
                            }),
                        ),
                )
            });
        Some(
            bar.child(
                div()
                    .ml_2()
                    .truncate()
                    .text_color(rgb(ds.muted))
                    .child(self.tr(if target.part() {
                        "takes.region"
                    } else {
                        "takes.whole"
                    })),
            ),
        )
    }
}
