//! Shared modulator panel dispatcher, LFO / Env switcher tabs, and collapsible Map / Multimap wing.
use crate::ui::{
    DawApp,
    components::{
        button::{choice_button, flat_control, led_dot},
        device_layout::{DeviceWidth, MOD_ROUTES_WING_W, device_wing},
    },
    modulation::ModulatorTab,
};
use elevate::musical::modulation::{ModRoute, ModSourceId};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};

const MAP_AMBER: u32 = 0xf59e0b;

impl DawApp {
    /// True when the auxiliary Quick-Target / Multimap wing should expand on the right.
    pub(in crate::ui::views) fn modulator_wing_open(&self) -> bool {
        self.lfo_map_armed() || self.lfo_ui.multimap_open
    }

    /// Canonical rack width for the LFO / Envelope Follower card (`308 px` compact, `512 px` with wing).
    pub(in crate::ui::views) fn modulator_card_width(&self) -> f32 {
        DeviceWidth::Compact.with_wing(self.modulator_wing_open(), MOD_ROUTES_WING_W)
    }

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
                choice_button(ds, "〜 LFO", !is_env, ds.cyan)
                    .id("mod-switch-lfo")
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
                choice_button(ds, "∿ Env", is_env, ds.accent)
                    .id("mod-switch-env")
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

    /// Compact 1-line active route readout shown below knobs when the routes wing is closed.
    pub(super) fn render_mod_compact_route_pill(
        &self,
        mod_id: ModSourceId,
        routes: &[ModRoute],
        primary_route: Option<ModRoute>,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if self.modulator_wing_open() {
            return None;
        }
        let route = primary_route?;
        let ds = &self.ds;
        let route_id = route.id;
        let primary_label = self.lfo_param_display_name(route.track, route.param);
        let extra = routes.len().saturating_sub(1);
        let text = if extra > 0 {
            format!("→ {primary_label} (+{extra})")
        } else {
            format!("→ {primary_label}")
        };
        Some(
            div()
                .w_full()
                .px(px(5.0))
                .py(px(2.0))
                .rounded(px(ds.radius_sm))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(4.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(9.5))
                        .text_color(rgb(ds.cyan))
                        .child(text),
                )
                .child(
                    flat_control(ds, false, ds.danger)
                        .id(("mod-primary-unmap", mod_id.0 as usize))
                        .px(px(4.0))
                        .h(px(15.0))
                        .text_size(px(9.5))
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
        )
    }

    /// Collapsible right-hand wing (`MOD_ROUTES_WING_W`) rendered only when `Map` is armed
    /// or `≡ N` Multimap is toggled open, keeping closed modulator cards `308 px` wide.
    pub(super) fn render_mod_routes_wing(
        &self,
        mod_id: ModSourceId,
        routes: &[ModRoute],
        is_mapping: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.modulator_wing_open() {
            return None;
        }
        let ds = &self.ds;
        let border_col = if is_mapping {
            MAP_AMBER
        } else {
            ds.frame_border()
        };
        let mut wing = device_wing(ds, MOD_ROUTES_WING_W - 12.0, border_col);

        if !routes.is_empty() {
            let mut list = div()
                .id(("mod-multimap-list", mod_id.0 as usize))
                .max_h(px(92.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(3.0));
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
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(3.0))
                                .flex_1()
                                .min_w_0()
                                .cursor_pointer()
                                .child(led_dot(
                                    if route_on { ds.cyan } else { ds.muted },
                                    5.0,
                                    route_on,
                                ))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(9.5))
                                        .text_color(rgb(if route_on { ds.text } else { ds.muted }))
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
                                .gap(px(1.5))
                                .child(
                                    flat_control(ds, false, ds.accent)
                                        .id(("mod-r-dec", route_id as usize))
                                        .px(px(3.5))
                                        .h(px(16.0))
                                        .text_size(px(9.5))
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
                                        .w(px(32.0))
                                        .text_center()
                                        .font_family("monospace")
                                        .text_size(px(9.0))
                                        .text_color(rgb(ds.cyan))
                                        .child(format!("{:+.0}%", depth * 100.0)),
                                )
                                .child(
                                    flat_control(ds, false, ds.accent)
                                        .id(("mod-r-inc", route_id as usize))
                                        .px(px(3.5))
                                        .h(px(16.0))
                                        .text_size(px(9.5))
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
                                        .px(px(3.5))
                                        .h(px(16.0))
                                        .text_size(px(9.5))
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
                                        .px(px(3.5))
                                        .h(px(16.0))
                                        .text_size(px(9.5))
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
            wing = wing.child(list);
        }

        if is_mapping || routes.is_empty() {
            let quick = self.lfo_quick_targets_for_selected_track();
            let last_vst = self.last_touched_vst_target();
            let mut pills = div()
                .id(("mod-quick-scroll", mod_id.0 as usize))
                .max_h(px(96.0))
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(2.5));
            for (idx, (t_id, param, label)) in quick.into_iter().enumerate() {
                pills = pills.child(
                    choice_button(ds, format!("+ {label}"), false, MAP_AMBER)
                        .id(("mod-quick-map", (mod_id.0 as usize) * 64 + idx))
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
                    choice_button(ds, format!("+ VST3: {vst_label}"), false, ds.cyan)
                        .id(("mod-quick-map-vst", mod_id.0 as usize))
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
            wing = wing
                .child(
                    div()
                        .text_size(px(9.0))
                        .text_color(rgb(if is_mapping { MAP_AMBER } else { ds.muted }))
                        .child(self.tr("lfo.quick_targets_hint")),
                )
                .child(pills);
        }

        Some(wing)
    }
}
