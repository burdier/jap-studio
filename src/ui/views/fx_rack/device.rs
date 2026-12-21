//! One effect or container card and its editing actions.
use super::*;

impl DawApp {
    pub(super) fn fx_device_card_width(&self, node: &FxNode) -> f32 {
        let id = node.id;
        if self.fx.collapsed_cards.contains(&id) {
            return DeviceWidth::Folded.px();
        }
        if node.children().is_some() {
            return DeviceWidth::Medium.px();
        }
        if let Some(comp) = self.lua_components.instances.get(&id) {
            let sc_open = self.fx.sidechain_open.contains(&id);
            return match comp.descriptor().id.as_str() {
                "hay.fx.double_volume" => DeviceWidth::Mini.px(),
                "hay.fx.limiter" => DeviceWidth::CompactNarrow.px(),
                "hay.fx.multiband_filter" => DeviceWidth::Console.px(),
                "hay.fx.compressor" if self.lua_components.patches.contains_key(&id) => {
                    crate::ui::components::device_layout::PATCH_WIDTH
                }
                "hay.fx.compressor" => {
                    let editor = self.lua_components.panels.editing(id).is_some();
                    let macro_on = self.lua_components.panels.for_fx(id).pressure.enabled;
                    DeviceWidth::Wide.compressor_width(sc_open, editor, macro_on)
                }
                "hay.fx.grain_cloud"
                | "hay.fx.grain_harmony"
                | "hay.fx.grain_reverse"
                | "hay.fx.ott" => DeviceWidth::Dual.px(),
                "hay.fx.transient" => DeviceWidth::Compact.with_wing(sc_open, SIDECHAIN_WING_W),
                _ => DeviceWidth::Compact.px(),
            };
        }
        match &node.kind {
            FxKind::Effect {
                plugin_id: TrackDevice::Vst3 { .. },
                ..
            } => DeviceWidth::CompactNarrow.with_wing(
                self.fx.sidechain_open.contains(&id)
                    && self
                        .vst_effects
                        .instances
                        .get(&id)
                        .is_some_and(|fx| fx.has_sidechain()),
                SIDECHAIN_WING_W,
            ),
            FxKind::Effect {
                plugin_id: TrackDevice::Hay { catalog_id },
                ..
            } if catalog_id == cabinet::ID => DeviceWidth::Medium.px(),
            _ if crate::ui::fx::analyzers::is_analyzer(node) => DeviceWidth::Medium.px(),
            FxKind::Effect { .. } => DeviceWidth::Mini.px(),
            _ => DeviceWidth::Medium.px(),
        }
    }
    pub(super) fn render_fx_device_card(
        &self,
        track_id: TrackId,
        chain: Option<&FxChain>,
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
            _ => String::new(),
        };

        let collapsed = self.fx.collapsed_cards.contains(&id);
        let header_preset = (!collapsed)
            .then(|| self.render_fx_header_preset_stepper(track_id, id, cx))
            .flatten();

        let header = device_header(ds, selected)
            .id(("fx-card-hdr", id.0 as usize))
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
            .when_some(header_preset, |bar, stepper| bar.child(stepper))
            .when(
                !collapsed
                    && self.lua_components.instances.get(&id).is_some_and(|c| {
                        c.descriptor().id == elevate::scripting::audio_components::panel::COMP
                    }),
                |bar| {
                    let editing = self.lua_components.patches.contains_key(&id);
                    let dsp = card_icon_btn(
                        ds,
                        ("fx-dsp", id.0 as usize),
                        if editing {
                            self.tr("dsp.close")
                        } else if node.dsp_patch.is_some() {
                            "DSP •"
                        } else {
                            "DSP"
                        },
                        self.tr("dsp.tip"),
                        ds.cyan,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) = this.execute_fx_at(
                                target,
                                if editing {
                                    "fx.dsp close"
                                } else {
                                    "fx.dsp open"
                                },
                            ) {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    );
                    if editing {
                        return bar.child(dsp);
                    }
                    bar.child(dsp).child(
                        card_icon_btn(
                            ds,
                            ("fx-edit-panel", id.0 as usize),
                            self.tr("panel.edit"),
                            self.tr("panel.tip"),
                            ds.accent,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Err(e) = this.execute_fx_at(target, "fx.panel edit") {
                                    this.status_message = e;
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                },
            )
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
            .when(!collapsed, |bar| {
                bar.child(
                    card_icon_btn(
                        ds,
                        ("fx-menu", id.0 as usize),
                        "⋯",
                        "Device menu (Move, Duplicate, Rename)",
                        ds.muted,
                    )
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

        let inner_body: AnyElement = if collapsed {
            self.render_collapsed_fx_strip_body(track_id, node, cx)
                .into_any_element()
        } else if let Some(editor) = self.lua_components.patches.get(&id) {
            self.render_comp_patch(target, node, editor, cx)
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
        let card = device_card(ds, self.fx_device_card_width(node), selected, node.enabled);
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
            .when(self.fx.show_levels, |card| {
                card.child(self.device_levels(track_id, node, collapsed, cx))
            })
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
                device_scroll_body(ElementId::from(("fx-card-body", id.0 as usize)))
                    .child(inner_body),
            )
    }
}
