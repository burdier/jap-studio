//! Shared modulator panel dispatcher, LFO / Env switcher tabs, and 1-click Map / Multimap footer.
use crate::ui::{
    DawApp,
    components::button::{flat_control, led_dot},
    modulation::ModulatorTab,
};
use elevate::musical::modulation::{ModRoute, ModSourceId};
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px, rgb};

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// Dispatches the Track FX modulator dock between LFO and Envelope Follower.
    pub(super) fn render_modulator_dock_panel(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.lfo_ui.tab {
            ModulatorTab::Lfo => self.render_lfo_panel(cx).into_any_element(),
            ModulatorTab::Env => self.render_env_follower_panel(cx).into_any_element(),
        }
    }

    pub(super) fn render_mod_type_switcher(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let ds = &self.ds;
        let is_env = self.env_tab_active();
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .child(
                flat_control(ds, !is_env, ds.cyan)
                    .id("mod-switch-lfo")
                    .h(px(20.0))
                    .px(px(6.0))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if !is_env { ds.cyan } else { ds.muted }))
                    .child("〜 LFO")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.open_lfo_panel(true);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, is_env, ds.accent)
                    .id("mod-switch-env")
                    .h(px(20.0))
                    .px(px(6.0))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if is_env { ds.accent } else { ds.muted }))
                    .child("∿ Env")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.open_env_follower_panel(true);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn append_mod_mapping_footer(
        &self,
        mut panel: gpui::Stateful<gpui::Div>,
        mod_id: ModSourceId,
        routes: &[ModRoute],
        primary_route: Option<ModRoute>,
        is_mapping: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let ds = &self.ds;
        let multimap_open = self.lfo_ui.multimap_open;
        let primary_label = primary_route
            .map(|r| self.lfo_param_display_name(r.track, r.param))
            .unwrap_or_else(|| self.tr("lfo.unmapped").to_string());

        if is_mapping || routes.is_empty() {
            let quick = self.lfo_quick_targets_for_selected_track();
            let last_vst = self.last_touched_vst_target();
            let mut pills = div().flex().flex_wrap().items_center().gap_1();
            for (idx, (t_id, param, label)) in quick.into_iter().enumerate() {
                pills = pills.child(
                    flat_control(ds, false, MAP_AMBER)
                        .id(("mod-quick-map", (mod_id.0 as usize) * 64 + idx))
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.text))
                        .child(format!("+ {label}"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.map_lfo_target(mod_id, t_id, param);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            if let Some((_, vst_label)) = last_vst {
                pills = pills.child(
                    flat_control(ds, false, ds.cyan)
                        .id(("mod-quick-map-vst", mod_id.0 as usize))
                        .px(px(6.0))
                        .py(px(2.0))
                        .text_size(px(10.0))
                        .text_color(rgb(ds.cyan))
                        .child(format!("+ VST3: {vst_label}"))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.map_lfo_last_touched_vst(mod_id);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                );
            }
            panel = panel.child(
                div()
                    .p(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(if is_mapping {
                        MAP_AMBER
                    } else {
                        ds.frame_border()
                    }))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_size(px(10.0))
                            .text_color(rgb(if is_mapping { MAP_AMBER } else { ds.muted }))
                            .child(self.tr("lfo.quick_targets_hint")),
                    )
                    .child(pills),
            );
        }

        if !routes.is_empty() {
            if multimap_open || routes.len() > 1 {
                let mut list = div()
                    .id(("mod-multimap-list", mod_id.0 as usize))
                    .max_h(px(78.0))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p(px(5.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()));
                for route in routes {
                    let route_id = route.id;
                    let depth = route.depth;
                    let route_on = route.enabled;
                    let name = self.lfo_param_display_name(route.track, route.param);
                    list = list.child(
                        div()
                            .id(("mod-route-row", route_id as usize))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap_1()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .cursor_pointer()
                                    .child(led_dot(
                                        if route_on { ds.cyan } else { ds.muted },
                                        5.5,
                                        route_on,
                                    ))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(10.0))
                                            .text_color(rgb(if route_on {
                                                ds.text
                                            } else {
                                                ds.muted
                                            }))
                                            .child(name),
                                    )
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            this.toggle_lfo_route_enabled(route_id);
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.0))
                                    .child(
                                        flat_control(ds, false, ds.accent)
                                            .id(("mod-r-dec", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("−")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, depth - 0.1);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(36.0))
                                            .text_center()
                                            .font_family("monospace")
                                            .text_size(px(10.0))
                                            .text_color(rgb(ds.cyan))
                                            .child(format!("{:+.0}%", depth * 100.0)),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.accent)
                                            .id(("mod-r-inc", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("+")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, depth + 0.1);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.cyan)
                                            .id(("mod-r-inv", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .child("±")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.set_lfo_route_depth(route_id, -depth);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    )
                                    .child(
                                        flat_control(ds, false, ds.danger)
                                            .id(("mod-r-del", route_id as usize))
                                            .px(px(4.0))
                                            .text_size(px(10.0))
                                            .text_color(rgb(ds.muted))
                                            .child("×")
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, _, cx| {
                                                    this.remove_lfo_route(route_id);
                                                    cx.stop_propagation();
                                                    cx.notify();
                                                }),
                                            ),
                                    ),
                            ),
                    );
                }
                panel = panel.child(list);
            } else if let Some(route) = primary_route {
                let route_id = route.id;
                panel = panel.child(
                    div()
                        .px(px(6.0))
                        .py(px(4.0))
                        .rounded(px(ds.radius_sm))
                        .bg(rgb(ds.panel))
                        .border_1()
                        .border_color(rgb(ds.frame_border()))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(10.0))
                                .text_color(rgb(ds.cyan))
                                .child(format!("→ {primary_label}")),
                        )
                        .child(
                            flat_control(ds, false, ds.danger)
                                .id(("mod-primary-unmap", mod_id.0 as usize))
                                .px(px(5.0))
                                .text_size(px(10.0))
                                .text_color(rgb(ds.muted))
                                .child("×")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.remove_lfo_route(route_id);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                );
            }
        }

        panel
    }
}
