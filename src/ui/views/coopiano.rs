//! The model's own Sevenpitch faceplate, independent of the workspace theme.
use crate::ui::components::keyboard::{NotePress, midi_keyboard};
use crate::{
    instruments::piano_params::ParamId::*,
    ui::{
        DawApp,
        components::button::{choice_button, led_dot},
        design::ThemePreset,
    },
};
use gpui::{Context, FontWeight, IntoElement, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(super) fn coopiano_panel(
        &self,
        cx: &mut Context<Self>,
        press: NotePress,
    ) -> impl IntoElement + use<> {
        let mut face = self.ds.clone();
        face.apply_theme(ThemePreset::Sevenpitch);
        let ds = &face;
        let model = &self.instrument;
        let mut piano_keys = face.clone();
        piano_keys.panel_dark = ds.text;
        piano_keys.text = ds.panel;
        let keyboard = midi_keyboard(model.layout(), &piano_keys, &|note| model.held(note), press);
        let status = model.resource_status();
        let ink = if model.loading() {
            ds.warning
        } else if status == "Ready" {
            ds.success
        } else {
            ds.muted
        };
        let title = div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(
                gpui::svg()
                    .data(include_bytes!("../../../assets/icons/coopiano.svg"))
                    .size(px(48.))
                    .text_color(rgb(ds.orange)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.accent))
                            .child("SEVENPITCH"),
                    )
                    .child(
                        div()
                            .text_size(px(25.))
                            .font_weight(FontWeight::BOLD)
                            .line_height(px(29.))
                            .child("Coopiano"),
                    )
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(ds.muted))
                            .id("coopiano-credits")
                            .tooltip(|w, cx| {
                                gpui::component::tooltip::Tooltip::new(include_str!(
                                    "../../../vendor/coopiano/LICENSE"
                                ))
                                .build(w, cx)
                            })
                            .child("Physical model by Peter Cooper"),
                    ),
            );
        let voices = div()
            .flex()
            .flex_col()
            .gap(px(7.))
            .child(div().text_color(rgb(ds.muted)).child("Character"))
            .child(
                div().flex().gap(px(4.)).children(
                    [
                        ("Intimate", 4200., 15.),
                        ("Natural", 12000., 40.),
                        ("Concert", 8800., 76.),
                    ]
                    .into_iter()
                    .enumerate()
                    .map(|(i, (name, cutoff, room))| {
                        let filtered = i != 1;
                        let active = model.param(ReverbSend) == room
                            && (model.param(FilterEnabled) > 0.5) == filtered
                            && (!filtered
                                || (model.param(Cutoff) == cutoff
                                    && model.param(FilterMode) == 0.
                                    && model.param(Resonance) == 0.7));
                        choice_button(ds, name, active, ds.accent)
                            .when(active, |b| {
                                b.bg(rgb(ds.text))
                                    .text_color(rgb(ds.panel))
                                    .hover(|s| s.bg(rgb(0x34342f)))
                            })
                            .id(("coopiano-character", i))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_piano_param(FilterMode, 0.);
                                    this.set_piano_param(Resonance, 0.7);
                                    this.set_piano_param(Cutoff, cutoff);
                                    this.set_piano_param(
                                        FilterEnabled,
                                        if filtered { 1. } else { 0. },
                                    );
                                    this.set_piano_param(ReverbSend, room);
                                    this.refresh_project_dirty();
                                    this.status_message = format!("Coopiano · {name}");
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            )
                    }),
                ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(rgb(ink))
                    .child(led_dot(ink, 6., false))
                    .child(status.to_owned()),
            );
        let knobs = div().flex().flex_wrap().items_center().children(
            [Expression, ReverbSend, Pan, MasterVolume, Sustain]
                .into_iter()
                .map(|id| self.piano_knob(ds, id, cx))
                .collect::<Vec<_>>(),
        );
        let controls = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(5.))
            .child(self.render_midi_button(cx))
            .child(self.render_midi_learn_button(cx))
            .child(self.render_record_button(cx))
            .child(self.render_capture_button(cx))
            .child(self.render_window_button(cx));
        div()
            .id("coopiano-panel")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .bg(rgb(ds.bg))
            .text_color(rgb(ds.text))
            .text_size(px(11.))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(14.))
                    .px(px(18.))
                    .py(px(11.))
                    .bg(rgb(ds.panel))
                    .border_b_1()
                    .border_color(rgb(ds.border))
                    .child(title)
                    .child(voices)
                    .child(knobs),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_between()
                    .flex_wrap()
                    .gap(px(5.))
                    .px(px(14.))
                    .py(px(5.))
                    .child(controls)
                    .child(
                        div()
                            .text_color(rgb(ds.muted))
                            .child("88 keys   ·   Stereo   ·   Sustain CC64"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(89.))
                    .max_h(px(248.))
                    .px(px(14.))
                    .pb(px(6.))
                    .child(keyboard),
            )
    }
}
