//! Track FX inspectors: multiple visible instances to compare points in the chain.
use crate::ui::{
    DawApp,
    components::{
        button::toggle_badge, device_layout::device_stack_body, spectrum::spectrum_panel,
    },
    fx::{FxTarget, analyzers::nodes},
};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};
impl DawApp {
    pub(in crate::ui) fn render_fx_analyzer_for(
        &self,
        id: elevate::musical::fx::FxId,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let node = self.fx_node(target)?;
        let enabled = node.enabled;
        let view = self
            .fx
            .analyzers
            .views
            .get(&crate::audio::analyzer::tap::TapPoint::Output(id))?;
        Some(
            device_stack_body(&self.ds)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .text_size(px(self.ds.caption()))
                        .text_color(rgb(self.ds.muted))
                        .child(if enabled {
                            "Spectrum · Output"
                        } else {
                            "Spectrum · Bypass"
                        })
                        .child(
                            toggle_badge(&self.ds, "↺", false, self.ds.cyan)
                                .id(("fx-spec-reset", id.0 as usize))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        let _ = this.execute_fx_at(target, "fx.spectrum.reset");
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                )
                .child(spectrum_panel(
                    crate::ui::spectrum::data(Some(&view.analyzer), view.mode, &self.ds),
                    view.mode,
                    cx.listener(move |this, _, _, cx| {
                        let _ = this.execute_fx_at(target, "fx.spectrum.previous");
                        cx.stop_propagation();
                        cx.notify();
                    }),
                    cx.listener(move |this, _, _, cx| {
                        let _ = this.execute_fx_at(target, "fx.spectrum.next");
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .text_size(px(9.))
                        .text_color(rgb(self.ds.muted))
                        .child(if enabled {
                            view.signal_status()
                        } else {
                            "Capture bypassed · audio untouched"
                        }),
                ),
        )
    }

    pub(in crate::ui) fn render_fx_analyzers(&self, cx: &mut Context<Self>) -> Div {
        let mut panel = div().flex().flex_col().gap_1().p_1();
        let Some(track) = self.tracks.get(self.cursor_row) else {
            return panel;
        };
        for (index, (node, enabled)) in nodes(&track.chain).into_iter().enumerate() {
            let Some(view) = self
                .fx
                .analyzers
                .views
                .get(&crate::audio::analyzer::tap::TapPoint::Output(node.id))
            else {
                continue;
            };
            let target = FxTarget {
                track: track.id,
                node: Some(node.id),
            };
            let selected = self.fx.current.is_some_and(|t| t.node == Some(node.id));
            let title = div()
                .flex()
                .justify_between()
                .items_center()
                .text_size(px(10.))
                .text_color(rgb(if selected {
                    self.ds.text
                } else {
                    self.ds.muted
                }))
                .child(format!(
                    "{} · {}{}",
                    index + 1,
                    node.name,
                    if enabled { "" } else { " · Bypass" }
                ))
                .child(div().cursor_pointer().child("↺").on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let _ = this.execute_fx_at(target, "fx.spectrum.reset");
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ));
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(title)
                    .child(spectrum_panel(
                        crate::ui::spectrum::data(Some(&view.analyzer), view.mode, &self.ds),
                        view.mode,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.execute_fx_at(target, "fx.spectrum.previous");
                            cx.stop_propagation();
                            cx.notify();
                        }),
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.execute_fx_at(target, "fx.spectrum.next");
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .text_size(px(9.))
                            .text_color(rgb(self.ds.muted))
                            .child(if enabled {
                                view.signal_status()
                            } else {
                                "Capture bypassed · audio untouched"
                            }),
                    ),
            );
        }
        panel
    }
}
