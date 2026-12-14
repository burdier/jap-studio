//! One effect or container card and its editing actions.
use super::*;

impl DawApp {
    pub(super) fn fx_device_card_width(&self, node: &FxNode) -> f32 {
        let id = node.id;
        if self.fx.collapsed_cards.contains(&id) {
            return 90.0;
        }
        if node.children().is_some() {
            return 340.0;
        }
        if let Some(comp) = self.lua_components.instances.get(&id) {
            let sc_open = self.fx.sidechain_open.contains(&id);
            return match comp.descriptor().id.as_str() {
                "hay.fx.double_volume" => 220.0,
                "hay.fx.limiter" => 380.0,
                "hay.fx.multiband_filter" => 700.0,
                "hay.fx.compressor" => {
                    if sc_open {
                        865.0
                    } else {
                        615.0
                    }
                }
                "hay.fx.transient" => {
                    if sc_open {
                        815.0
                    } else {
                        565.0
                    }
                }
                "hay.fx.ott" | "hay.fx.echo" | "hay.fx.reverb" => 610.0,
                _ => 560.0,
            };
        }
        match &node.kind {
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            } => {
                if self.fx.sidechain_open.contains(&id) {
                    585.0
                } else {
                    355.0
                }
            }
            FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                ..
            } if catalog_id == cabinet::ID => 500.0,
            _ if crate::ui::fx::analyzers::is_analyzer(node) => 360.0,
            FxKind::Effect { .. } => 210.0,
            _ => 340.0,
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_fx_device_card(
        &self,
        track_id: TrackId,
        chain: Option<&FxChain>,
        siblings: &[FxNode],
        index: usize,
        node: &FxNode,
        parallel_parent: Option<FxId>,
        band_label: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let id = node.id;
        let target = FxTarget {
            track: track_id,
            node: Some(id),
        };
        let selected = self.fx.current.is_some_and(|c| c.node == Some(id));
        let prev_id = index
            .checked_sub(1)
            .and_then(|i| siblings.get(i))
            .map(|n| n.id);
        let next_id = siblings.get(index + 1).map(|n| n.id);
        let is_container = node.children().is_some();
        let locked_band = chain.is_some_and(|c| is_crossover_band(c.nodes(), id));
        let is_mode_container = !locked_band
            && matches!(
                node.kind,
                FxKind::SerialChain { .. } | FxKind::ParallelChain { .. }
            );
        let is_parallel_container = matches!(node.kind, FxKind::ParallelChain { .. });
        let is_vst = matches!(
            node.kind,
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            }
        );
        let kind_badge = match &node.kind {
            FxKind::SerialChain { .. } | FxKind::ParallelChain { .. } if locked_band => {
                "Band".to_string()
            }
            FxKind::Crossover { hz, .. } => format!("{hz} Hz"),
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            } => "VST3".to_string(),
            FxKind::Effect { .. } => "FX".to_string(),
            _ => String::new(),
        };

        let collapsed = self.fx.collapsed_cards.contains(&id);

        let header = div()
            .id(("fx-card-hdr", id.0 as usize))
            .h(px(28.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(4.0))
            .px(px(6.0))
            .bg(rgb(if selected {
                blend_color(ds.panel, ds.accent, 14)
            } else {
                ds.panel
            }))
            .border_b_1()
            .border_color(rgb(if selected {
                ds.accent
            } else {
                ds.frame_border()
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        if !this.fx.collapsed_cards.remove(&id) {
                            this.fx.collapsed_cards.insert(id);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }
                }),
            )
            .child(
                div()
                    .id(("fx-card-power", id.0 as usize))
                    .w(px(16.0))
                    .h(px(16.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .bg(rgba(if node.enabled {
                        (ds.success << 8) | 0x28
                    } else {
                        0xffffff10
                    }))
                    .tooltip(|window, cx| Tooltip::new("Enable / Bypass (B)").build(window, cx))
                    .child(led_dot(
                        if node.enabled { ds.success } else { ds.muted },
                        6.0,
                        node.enabled,
                    ))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.edit_fx(track_id, FxEdit::Toggle(id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(!collapsed, |bar| {
                bar.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if node.enabled { ds.text } else { ds.muted }))
                        .child(node.name.clone()),
                )
            })
            .when(!collapsed && is_mode_container, |bar| {
                bar.child(self.render_container_mode_switch(
                    track_id,
                    id,
                    is_parallel_container,
                    "fx-card-mode",
                    cx,
                ))
            })
            .when(!collapsed && !kind_badge.is_empty(), |bar| {
                bar.child(badge_tag(ds, kind_badge, ds.muted))
            })
            .child(
                card_icon_btn(
                    ds,
                    ("fx-fold", id.0 as usize),
                    if collapsed { "+" } else { "–" },
                    if collapsed {
                        "Expand FX card (or double-click header)"
                    } else {
                        "Collapse FX card to compact strip (or double-click header)"
                    },
                    ds.accent,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if !this.fx.collapsed_cards.remove(&id) {
                            this.fx.collapsed_cards.insert(id);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                ),
            )
            .when_some(
                prev_id.filter(|_| !collapsed && !locked_band),
                |bar, target_id| {
                    bar.child(
                        card_icon_btn(ds, ("fx-left", id.0 as usize), "◀", "Move left", ds.text)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = this.edit_fx(
                                        track_id,
                                        FxEdit::Move(id, FxPlacement::Before(target_id)),
                                    ) {
                                        this.status_message = e;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                },
            )
            .when_some(
                next_id.filter(|_| !collapsed && !locked_band),
                |bar, target_id| {
                    bar.child(
                        card_icon_btn(ds, ("fx-right", id.0 as usize), "▶", "Move right", ds.text)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = this.edit_fx(
                                        track_id,
                                        FxEdit::Move(id, FxPlacement::After(target_id)),
                                    ) {
                                        this.status_message = e;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                },
            )
            .when(!collapsed && is_container, |bar| {
                bar.child(
                    card_icon_btn(
                        ds,
                        ("fx-enter", id.0 as usize),
                        "›",
                        "Expand container in the Rack",
                        ds.cyan,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.fx.rack_container = Some((track_id, id));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
            })
            .when(!collapsed && is_vst, |bar| {
                bar.child(
                    card_icon_btn(
                        ds,
                        ("fx-gui", id.0 as usize),
                        "GUI",
                        "Open VST3 window",
                        ds.cyan,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.execute_fx_at(target, "fx.parameters");
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
            })
            .when(!collapsed, |bar| {
                bar.child(
                    card_icon_btn(ds, ("fx-menu", id.0 as usize), "⋯", "Device menu", ds.muted)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.open_fx_menu(target, event.position);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            })
            .when(!locked_band, |bar| {
                bar.child(
                    card_icon_btn(ds, ("fx-del", id.0 as usize), "×", "Remove", ds.danger)
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Err(e) = this.edit_fx(track_id, FxEdit::Remove(id)) {
                                    this.status_message = e;
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
            });

        let preset_strip = (!collapsed)
            .then(|| self.render_fx_preset_strip(track_id, id, cx))
            .flatten();

        let inner_body: AnyElement = if collapsed {
            self.render_collapsed_fx_strip_body(track_id, node, cx)
                .into_any_element()
        } else if self.lua_components.instances.contains_key(&id) {
            self.render_lua_component_controls(target, cx)
                .into_any_element()
        } else if is_vst {
            self.render_vst3_fx_controls(target, cx).into_any_element()
        } else if crate::ui::fx::analyzers::is_analyzer(node) {
            self.render_fx_analyzer_for(id, target, cx)
                .unwrap_or_else(|| {
                    div()
                        .p_3()
                        .text_xs()
                        .text_color(rgb(ds.muted))
                        .child("Spectrum")
                })
                .into_any_element()
        } else if matches!(
            &node.kind,
            FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                ..
            } if catalog_id == cabinet::ID
        ) {
            self.cabinet_panel_for(target, cx)
                .unwrap_or_else(|| div().p_3().text_xs().child("Convolver"))
                .into_any_element()
        } else if node.children().is_some() {
            self.render_container_tree_body(track_id, chain, node, cx)
                .into_any_element()
        } else if let FxKind::Effect { parameters, .. } = &node.kind {
            let gain = parameters.get(&0).copied().unwrap_or(1.0);
            super::super::lua_component::knobs::render_generic_gain_controls(
                self, ds, track_id, id, gain, cx,
            )
            .child(
                choice_control(ds, false, ds.accent)
                    .id(("fx-edit-params", id.0 as usize))
                    .h(px(22.0))
                    .px(px(8.0))
                    .justify_center()
                    .text_xs()
                    .child("Edit parameters…")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let _ = this.execute_fx_at(target, "fx.parameters");
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .into_any_element()
        } else {
            div().into_any_element()
        };

        let style = TreeStyle::from(ds);
        let drag = FxDrag {
            track: track_id,
            node: id,
            label: node.name.clone(),
            style,
        };
        let drop_accent = if is_container { ds.cyan } else { ds.accent };
        let card = device_card(ds, selected, node.enabled).w(px(self.fx_device_card_width(node)));
        card.id(("fx-device-card", id.0 as usize))
            .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<FxDrag>(move |s, _, _, _| s.border_color(rgb(drop_accent)))
            .on_drop(cx.listener(move |this, drag: &FxDrag, _, cx| {
                if drag.track != track_id {
                    this.transfer_fx_node(drag.track, drag.node, track_id, this.alt_modifier, cx);
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                let valid = this
                    .fx_chain(track_id)
                    .is_some_and(|c| accepts_card_drop(c, drag, track_id, Some(id)));
                if valid && drag.node != id {
                    let place = if is_container {
                        FxPlacement::Inside(Some(id))
                    } else {
                        FxPlacement::Before(id)
                    };
                    if let Err(e) = this.edit_fx(track_id, FxEdit::Move(drag.node, place)) {
                        this.status_message = e;
                    }
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.fx.current = Some(target);
                    this.fx.select_request = Some(target);
                    if is_vst {
                        this.ensure_vst_params_loaded(
                            crate::ui::automation_picker::VstParamCacheKey::Fx(id),
                            cx,
                        );
                    }
                    cx.notify();
                }),
            )
            .child(header)
            .when_some(preset_strip, |card, bar| card.child(bar))
            .when_some(band_label.filter(|_| !collapsed), |card, label| {
                card.child(
                    div()
                        .px(px(8.0))
                        .py(px(3.0))
                        .bg(rgb(ds.panel))
                        .border_b_1()
                        .border_color(rgb(ds.frame_border()))
                        .text_size(px(9.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(ds.cyan))
                        .child(label),
                )
            })
            .when_some(parallel_parent.filter(|_| !collapsed), |card, parent_id| {
                card.child(self.render_parallel_mix_controls(
                    track_id,
                    parent_id,
                    node,
                    "fx-card-mix",
                    cx,
                ))
            })
            .child(
                div()
                    .id(("fx-card-body", id.0 as usize))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(inner_body),
            )
    }
}
