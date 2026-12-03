//! External instrument summary; its controls are drawn by the plugin in IPlugView.
use crate::ui::{DawApp, components::button::pill_button};
use gpui::{Context, IntoElement, MouseButton, div, prelude::*, rgb};
impl DawApp {
    pub(in crate::ui) fn render_vst(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ds = &self.ds;
        let last_touched = self.last_touched_vst_target();
        let learn_label = last_touched
            .as_ref()
            .map(|(_, label)| format!("MIDI Learn · {label}"))
            .unwrap_or_else(|| "MIDI Learn last VST3".into());
        let auto_label = last_touched
            .as_ref()
            .map(|(_, label)| format!("⚡ Automate · {label}"))
            .unwrap_or_else(|| "⚡ Automate last VST3".into());
        div()
            .flex_1()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .child(
                self.tracks
                    .get(self.cursor_row)
                    .and_then(|track| track.instrument)
                    .map_or("VST3", |id| self.vst_name(id))
                    .to_string(),
            )
            .child("Use the plugin's native window to edit its sound. Move any knob and click MIDI Learn to map it to a controller.")
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        pill_button(ds, "Open native editor", false, ds.accent).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.execute_vst_command("instrument.vst3.editor", cx);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        pill_button(
                            ds,
                            learn_label,
                            self.midi_mapper.learn_mode(),
                            ds.cyan,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.arm_last_touched_vst_learn();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(
                        pill_button(ds, auto_label, false, ds.accent).on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.automate_last_touched_vst();
                                cx.notify();
                            }),
                        ),
                    )
                    .child(pill_button(ds, "Remove", false, ds.danger).on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.execute_vst_command("instrument.vst3.remove", cx);
                            cx.notify();
                        }),
                    )),
            )
            .child(self.status_message.clone())
    }
}
