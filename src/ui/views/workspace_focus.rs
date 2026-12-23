//! Expanded view: presents the same entity/editor while preserving the underlying layout.
use crate::ui::{
    CenterView, DawApp,
    components::{
        button::{flat_control, led_dot},
        window_frame::{module_container, window_caption_button},
    },
    workspace_focus::Panel,
};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, StyleRefinement, div,
    prelude::*, px, rgb,
};
impl DawApp {
    pub(in crate::ui) fn workspace_zoom_button(&self, cx: &mut Context<Self>) -> Div {
        let expanded = self.workspace_focus.expanded.is_some();
        flat_control(&self.ds, expanded, self.ds.accent)
            .h(px(24.0))
            .px(px(9.0))
            .gap(px(5.0))
            .rounded(px(self.ds.radius_md))
            .text_size(px(10.5))
            .text_color(rgb(if expanded {
                self.ds.accent
            } else {
                self.ds.muted
            }))
            .child(if expanded {
                "⤡ Restore (F11 / Esc)"
            } else {
                "⤢ F11"
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.execute_command_with_context("view.maximize", window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
    pub(super) fn render_expanded_workspace(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.workspace_focus.expanded?;
        let panel_name = panel.label(self.center_view);
        let content = match panel {
            Panel::Audio => self
                .render_sample_editor(self.edited_sample()?, cx)
                .into_any_element(),
            Panel::PianoRoll => self
                .render_piano_roll(&self.piano_roll_focus, cx)
                .into_any_element(),
            Panel::Instrument => self.render_instrument(cx).into_any_element(),
            Panel::Fx => self.render_fx_rack(cx).into_any_element(),
            Panel::Explorer => self
                .explorer
                .view
                .clone()
                .cached(StyleRefinement::default().size_full())
                .into_any_element(),
            Panel::Arrangement => self.render_arrangement(cx).into_any_element(),
            Panel::Center => match self.center_view {
                CenterView::Session => self.render_pattern(cx).into_any_element(),
                CenterView::Mixer => self.render_mixer(cx).into_any_element(),
                CenterView::Arrangement => self.render_arrangement(cx).into_any_element(),
            },
        };
        Some(
            module_container(&self.ds, true)
                .flex_1()
                .min_h_0()
                .min_w_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .h(px(32.))
                        .flex_shrink_0()
                        .flex()
                        .justify_between()
                        .items_center()
                        .px_3()
                        .bg(rgb(self.ds.panel_dark))
                        .border_b_1()
                        .border_color(rgb(self.ds.module_border()))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(7.0))
                                .text_xs()
                                .child(led_dot(self.ds.accent, 6.0, true))
                                .child(
                                    div()
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(rgb(self.ds.text))
                                        .child(format!("EXPANDED PANEL · {panel_name}")),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(self.workspace_zoom_button(cx))
                                .child(
                                    window_caption_button(
                                        &self.ds,
                                        "expanded-restore-close",
                                        "×",
                                        "Restore layout (Esc)",
                                        false,
                                        self.ds.danger,
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, _, window, cx| {
                                            this.execute_command_with_context(
                                                "view.maximize",
                                                window,
                                                cx,
                                            );
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                                ),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(content),
                )
                .into_any_element(),
        )
    }
}
