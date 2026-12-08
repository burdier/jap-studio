//! Bottom horizontal effects rack inspired by Ableton Live.
//! Each container is its own editable tree and directly chooses `Series` or `Parallel` mode.
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{flat_control, led_dot, machined_bevel, machined_fill, panel_shadow},
        slider::slider_bar,
        tree::TreeStyle,
    },
    design::blend_color,
    fx::{FxDrag, FxTarget},
    workspace_focus::{BottomTab, Panel},
};
use elevate::musical::{
    fx::{BranchMix, FxChain, FxEdit, FxId, FxKind, FxNode, FxPlacement, cabinet},
    track::{MASTER_TRACK_ID, TrackDevice, TrackId},
};
use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, MouseButton, MouseDownEvent, StyleRefinement,
    component::tooltip::Tooltip, div, prelude::*, px, rgb, rgba,
};
use std::rc::Rc;

const MAP_AMBER: u32 = 0xf59e0b;

const QUICK_FX: &[(&str, &str)] = &[
    ("Filter", "hay.fx.filter"),
    ("EQ 3-Band", "hay.fx.multiband_filter"),
    ("Compressor", "hay.fx.compressor"),
    ("Saturator", "hay.fx.saturator"),
    ("OTT", "hay.fx.ott"),
    ("Echo", "hay.fx.echo"),
    ("Reverb", "hay.fx.reverb"),
    ("Limiter", "hay.fx.limiter"),
    ("Transient", "hay.fx.transient"),
    ("Mod", "hay.fx.modulation"),
];

fn container_path(nodes: &[FxNode], id: FxId, path: &mut Vec<FxId>) -> bool {
    for node in nodes {
        path.push(node.id);
        if node.id == id
            || node
                .children()
                .is_some_and(|children| container_path(children, id, path))
        {
            return true;
        }
        path.pop();
    }
    false
}

fn is_crossover_band(nodes: &[FxNode], id: FxId) -> bool {
    for node in nodes {
        if let FxKind::Crossover { branches, .. } = &node.kind {
            if branches.iter().any(|b| b.id == id) {
                return true;
            }
            if is_crossover_band(branches, id) {
                return true;
            }
        } else if let Some(children) = node.children()
            && is_crossover_band(children, id)
        {
            return true;
        }
    }
    false
}

fn accepts_card_drop(
    chain: &FxChain,
    drag: &FxDrag,
    track_id: TrackId,
    target: Option<FxId>,
) -> bool {
    drag.track == track_id
        && chain
            .find(drag.node)
            .is_some_and(|node| target.is_none_or(|id| node.find(id).is_none()))
}

fn device_card(ds: &DesignSystem, selected: bool, enabled: bool) -> Div {
    let border = if selected {
        blend_color(ds.module_border(), ds.accent, 65)
    } else {
        ds.module_border()
    };
    div()
        .w(px(312.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(ds.radius_md))
        .bg(machined_fill(ds, ds.panel_dark))
        .border_1()
        .border_color(rgb(border))
        .shadow(machined_bevel(ds, selected))
        .when(!enabled, |card| card.opacity(0.68))
}

impl DawApp {
    fn fx_device_card_width(&self, node: &FxNode) -> f32 {
        if node.children().is_some() {
            return 340.0;
        }
        let id = node.id;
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
                    520.0
                } else {
                    290.0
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

    pub(in crate::ui) fn render_fx_rack(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let master = self.fx.master_focus;
        let track_id = if master {
            MASTER_TRACK_ID
        } else {
            self.tracks
                .get(self.cursor_row)
                .map_or(MASTER_TRACK_ID, |t| t.id)
        };
        let has_tracks = !self.tracks.is_empty();
        let active_track = (!master)
            .then(|| self.tracks.get(self.cursor_row))
            .flatten();
        let owner_label = if master {
            "Master Bus".to_string()
        } else if let Some(track) = active_track {
            format!("Track {} · {}", self.cursor_row + 1, track.name)
        } else {
            "No track".to_string()
        };

        let chain = if master {
            Some(&self.master_chain)
        } else {
            active_track.map(|t| &t.chain)
        };

        let mut path = Vec::new();
        if let (Some(chain), Some((c_track, c_id))) = (chain, self.fx.rack_container)
            && c_track == track_id
        {
            let _ = container_path(chain.nodes(), c_id, &mut path);
        }
        let container_id = path.last().copied();
        let container = chain.and_then(|c| container_id.and_then(|id| c.find(id)));
        let parent_container = path.iter().rev().nth(1).copied();
        let nodes = container
            .and_then(FxNode::children)
            .or_else(|| chain.map(|c| c.nodes()))
            .unwrap_or(&[]);

        // Target the active container (or `None` at root) to always insert at the end of the current level
        // without accidentally nesting the new FX inside the last sibling container.
        let insert_target = FxTarget {
            track: track_id,
            node: container_id,
        };

        let breadcrumb = if path.is_empty() {
            None
        } else {
            let names: Vec<_> = path
                .iter()
                .filter_map(|id| chain.and_then(|c| c.find(*id)).map(|n| n.name.as_str()))
                .collect();
            Some(names.join(" › "))
        };

        let container_mode_switch = container.and_then(|node| {
            let id = node.id;
            let locked_band = chain.is_some_and(|c| is_crossover_band(c.nodes(), id));
            if locked_band {
                return None;
            }
            match &node.kind {
                FxKind::SerialChain { .. } => Some((id, false, None)),
                FxKind::ParallelChain { .. } => Some((id, true, None)),
                FxKind::Crossover { hz, .. } => Some((id, false, Some(*hz))),
                FxKind::Effect { .. } => None,
            }
        });

        let is_env_tab = self.env_tab_active();
        let lfo_open = self.lfo_ui.open && !is_env_tab;
        let lfo_armed = self
            .lfo_ui
            .mapping_lfo
            .is_some_and(|id| self.timeline.modulation.lfo(id).is_some());
        let lfo_total = self.timeline.modulation.lfos.len();
        let lfo_routes = active_track.map_or(0, |t| {
            self.timeline
                .modulation
                .routes
                .iter()
                .filter(|r| {
                    r.track == t.id
                        && r.enabled
                        && r.depth.abs() > 1e-6
                        && self
                            .timeline
                            .modulation
                            .lfo(r.source)
                            .is_some_and(|l| l.enabled)
                })
                .count()
        });
        let lfo_accent = if lfo_armed { MAP_AMBER } else { ds.cyan };
        let lfo_badge = if lfo_armed {
            self.tr("lfo.map_armed_short").to_string()
        } else if lfo_routes > 0 {
            format!("{lfo_routes}·ON")
        } else if lfo_total > 0 {
            format!("{lfo_total}")
        } else {
            String::new()
        };

        let env_open = self.lfo_ui.open && is_env_tab;
        let env_armed = self
            .lfo_ui
            .mapping_lfo
            .is_some_and(|id| self.timeline.modulation.env_follower(id).is_some());
        let env_total = self.timeline.modulation.env_followers.len();
        let env_routes = active_track.map_or(0, |t| self.track_env_count(t.id));
        let env_accent = if env_armed { MAP_AMBER } else { ds.accent };
        let env_badge = if env_armed {
            self.tr("lfo.map_armed_short").to_string()
        } else if env_routes > 0 {
            format!("{env_routes}·ON")
        } else if env_total > 0 {
            format!("{env_total}")
        } else {
            String::new()
        };

        let top_bar = div()
            .min_h(px(30.0))
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .px(px(10.0))
            .py(px(4.0))
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.module_border()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .when(has_tracks, |row| {
                        row.child(
                            flat_control(ds, !master, ds.accent)
                                .id("fx-owner-track")
                                .h(px(22.0))
                                .px(px(8.0))
                                .gap(px(4.0))
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(if !master { ds.text } else { ds.muted }))
                                .when(!master, |el| el.child(led_dot(ds.accent, 4.5, true)))
                                .child(
                                    active_track
                                        .map(|t| format!("Track: {}", t.name))
                                        .unwrap_or_else(|| "Track".into()),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        this.fx.master_focus = false;
                                        this.fx.rack_container = None;
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                )
                                .when_some(active_track.map(|t| t.id), |btn, owner_id| {
                                    let drop_accent = ds.accent;
                                    btn.drag_over::<FxDrag>(move |s, _, _, _| {
                                        s.border_color(rgb(drop_accent))
                                    })
                                    .on_drop(cx.listener(
                                        move |this, drag: &FxDrag, _, cx| {
                                            this.transfer_fx_node(
                                                drag.track,
                                                drag.node,
                                                owner_id,
                                                this.alt_modifier,
                                                cx,
                                            );
                                            cx.stop_propagation();
                                            cx.notify();
                                        },
                                    ))
                                }),
                        )
                    })
                    .child(
                        flat_control(ds, master, ds.cyan)
                            .id("fx-owner-master")
                            .h(px(22.0))
                            .px(px(8.0))
                            .gap(px(4.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if master { ds.text } else { ds.muted }))
                            .when(master, |el| el.child(led_dot(ds.cyan, 4.5, true)))
                            .child("Master")
                            .drag_over::<FxDrag>({
                                let c = ds.cyan;
                                move |s, _, _, _| s.border_color(rgb(c))
                            })
                            .on_drop(cx.listener(|this, drag: &FxDrag, _, cx| {
                                this.transfer_fx_node(
                                    drag.track,
                                    drag.node,
                                    elevate::musical::track::MASTER_TRACK_ID,
                                    this.alt_modifier,
                                    cx,
                                );
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.show_master_fx();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when_some(breadcrumb, |row, trail| {
                        let back_accent = ds.cyan;
                        row.child(
                            flat_control(ds, false, ds.cyan)
                                .id("fx-rack-back")
                                .h(px(22.0))
                                .px(px(7.0))
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.0))
                                .text_color(rgb(ds.cyan))
                                .child("↑ Up")
                                .drag_over::<FxDrag>(move |s, _, _, _| {
                                    s.border_color(rgb(back_accent))
                                })
                                .on_drop(cx.listener(move |this, drag: &FxDrag, _, cx| {
                                    if drag.track == track_id {
                                        if let Err(e) = this.edit_fx(
                                            track_id,
                                            FxEdit::Move(
                                                drag.node,
                                                FxPlacement::Inside(parent_container),
                                            ),
                                        ) {
                                            this.status_message = e;
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }
                                }))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.fx.rack_container =
                                            parent_container.map(|id| (track_id, id));
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            div()
                                .text_size(px(10.5))
                                .text_color(rgb(ds.accent))
                                .child(format!("Root › {trail}")),
                        )
                    })
                    .when_some(container_mode_switch, |row, (cid, is_parallel, cut_hz)| {
                        if let Some(hz) = cut_hz {
                            row.child(
                                div()
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded(px(ds.radius_sm))
                                    .bg(rgb(ds.panel_dark))
                                    .text_size(px(10.0))
                                    .text_color(rgb(ds.cyan))
                                    .child(format!("Bands · {hz} Hz")),
                            )
                        } else {
                            row.child(self.render_container_mode_switch(
                                track_id,
                                cid,
                                is_parallel,
                                "fx-hdr-mode",
                                cx,
                            ))
                        }
                    })
                    .when(container_id.is_none(), |row| {
                        row.child(
                            div()
                                .text_size(px(10.0))
                                .text_color(rgb(ds.muted))
                                .child(format!("{owner_label} · {} FX", nodes.len())),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        flat_control(ds, false, ds.accent)
                            .id("fx-rack-add-palette")
                            .h(px(22.0))
                            .px(px(9.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.accent))
                            .child("+ Add FX")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if this.tracks.is_empty() && !master {
                                        this.status_message =
                                            "Create or select a track to add effects".into();
                                    } else {
                                        this.open_fx_palette(insert_target);
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .when(
                        !matches!(container.map(|n| &n.kind), Some(FxKind::Crossover { .. })),
                        |bar| {
                            bar.child(
                                flat_control(ds, false, ds.cyan)
                                    .id("fx-rack-add-container")
                                    .h(px(22.0))
                                    .px(px(8.0))
                                    .rounded(px(ds.radius_sm))
                                    .text_size(px(10.0))
                                    .text_color(rgb(ds.text))
                                    .tooltip(|window, cx| {
                                        Tooltip::new(
                                            "Add container (tree with Series or Parallel mode)",
                                        )
                                        .build(window, cx)
                                    })
                                    .child("+ Container")
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |this, _, _, cx| {
                                            if let Err(e) =
                                                this.execute_fx_at(insert_target, "fx.container")
                                            {
                                                this.status_message = e;
                                            }
                                            cx.stop_propagation();
                                            cx.notify();
                                        }),
                                    ),
                            )
                        },
                    )
                    .child(
                        flat_control(ds, lfo_open || lfo_armed, lfo_accent)
                            .id("fx-rack-toggle-lfo")
                            .h(px(22.0))
                            .px(px(7.0))
                            .gap(px(4.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .text_color(rgb(if lfo_open || lfo_armed || lfo_routes > 0 {
                                lfo_accent
                            } else {
                                ds.muted
                            }))
                            .when(lfo_open || lfo_armed || lfo_routes > 0, |el| {
                                el.child(led_dot(lfo_accent, 4.5, true))
                            })
                            .child("〜 LFO")
                            .when(!lfo_badge.is_empty(), |el| {
                                el.child(
                                    div()
                                        .font_family("monospace")
                                        .text_size(px(9.5))
                                        .child(lfo_badge),
                                )
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.toggle_lfo_panel();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, env_open || env_armed, env_accent)
                            .id("fx-rack-toggle-env")
                            .h(px(22.0))
                            .px(px(7.0))
                            .gap(px(4.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .text_color(rgb(if env_open || env_armed || env_routes > 0 {
                                env_accent
                            } else {
                                ds.muted
                            }))
                            .when(env_open || env_armed || env_routes > 0, |el| {
                                el.child(led_dot(env_accent, 4.5, true))
                            })
                            .child("∿ Env")
                            .when(!env_badge.is_empty(), |el| {
                                el.child(
                                    div()
                                        .font_family("monospace")
                                        .text_size(px(9.5))
                                        .child(env_badge),
                                )
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.toggle_env_follower_panel();
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, !self.fx.rack_tree_mode, ds.accent)
                            .id("fx-mode-horizontal")
                            .h(px(22.0))
                            .px(px(7.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .text_color(rgb(if !self.fx.rack_tree_mode {
                                ds.text
                            } else {
                                ds.muted
                            }))
                            .child("Rack →")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.fx.rack_tree_mode = false;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, self.fx.rack_tree_mode, ds.accent)
                            .id("fx-mode-tree")
                            .h(px(22.0))
                            .px(px(7.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .text_color(rgb(if self.fx.rack_tree_mode {
                                ds.text
                            } else {
                                ds.muted
                            }))
                            .child("Tree")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.fx.rack_tree_mode = true;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(self.render_fx_chain_preset_bar(track_id, cx)),
            );

        let body: AnyElement = if self.fx.rack_tree_mode {
            let lua_component = self.selected_lua_component();
            let vst3_fx = self.selected_vst3_fx();
            let cabinet = self.cabinet_panel(cx);
            let analyzers = chain.is_some_and(|c| !crate::ui::fx::analyzers::nodes(c).is_empty());
            div()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .flex()
                .gap(px(6.0))
                .p(px(6.0))
                .child(
                    div().w(px(320.0)).h_full().flex_shrink_0().child(
                        self.fx
                            .view
                            .clone()
                            .cached(StyleRefinement::default().size_full()),
                    ),
                )
                .child(
                    div()
                        .id("fx-tree-detail-scroll")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_x_scroll()
                        .flex()
                        .items_stretch()
                        .gap(px(6.0))
                        .when_some(lua_component, |row, target| {
                            let w = target
                                .node
                                .and_then(|nid| {
                                    self.fx_node(target)
                                        .map(|n| (nid, self.fx_device_card_width(n)))
                                })
                                .map_or(560.0, |(_, w)| w);
                            row.child(
                                device_card(ds, true, true)
                                    .w(px(w))
                                    .id("fx-tree-lua-detail")
                                    .overflow_y_scroll()
                                    .child(self.render_lua_component_controls(target, cx)),
                            )
                        })
                        .when_some(vst3_fx, |row, target| {
                            let w = self
                                .fx_node(target)
                                .map_or(290.0, |n| self.fx_device_card_width(n));
                            row.child(
                                device_card(ds, true, true)
                                    .w(px(w))
                                    .child(self.render_vst3_fx_controls(target, cx)),
                            )
                        })
                        .when_some(cabinet, |row, cab| {
                            row.child(
                                device_card(ds, true, true)
                                    .w(px(500.0))
                                    .id("fx-tree-cab-detail")
                                    .overflow_y_scroll()
                                    .child(cab),
                            )
                        })
                        .when(analyzers, |row| {
                            row.child(
                                device_card(ds, false, true)
                                    .w(px(360.0))
                                    .id("fx-tree-analyzers-detail")
                                    .overflow_y_scroll()
                                    .child(self.render_fx_analyzers(cx)),
                            )
                        })
                        .when(self.lfo_ui.open, |row| {
                            row.child(
                                device_card(ds, false, true)
                                    .w(px(540.0))
                                    .id("fx-tree-lfo-detail")
                                    .overflow_y_scroll()
                                    .child(self.render_modulator_dock_panel(cx)),
                            )
                        }),
                )
                .into_any_element()
        } else {
            self.render_horizontal_device_strip(
                track_id,
                active_track,
                chain,
                container,
                nodes,
                insert_target,
                cx,
            )
            .into_any_element()
        };

        div()
            .id("fx-rack-module")
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(ds.bg))
            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                this.workspace_focus.active = Panel::Fx;
                if !this.fx.view.read(cx).focus.is_focused(window) {
                    window.focus(&this.focus_handle, cx);
                }
                this.sync_midi_focus();
            }))
            .child(top_bar)
            .when_some(active_track.filter(|t| t.hilo.is_some()), |rack, group| {
                rack.child(self.render_rack_hilo_strip(group.id, cx))
            })
            .child(body)
    }

    fn render_container_mode_switch(
        &self,
        track_id: TrackId,
        container_id: FxId,
        is_parallel: bool,
        prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        div()
            .flex()
            .items_center()
            .gap(px(2.0))
            .p(px(1.5))
            .rounded(px(4.0))
            .bg(rgb(ds.bg))
            .border_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .id((prefix, container_id.0 as usize * 2))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgba(if !is_parallel {
                        (ds.accent << 8) | 0x34
                    } else {
                        0x00000000
                    }))
                    .text_size(px(9.0))
                    .font_weight(if !is_parallel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if !is_parallel { ds.accent } else { ds.muted }))
                    .tooltip(|window, cx| {
                        Tooltip::new("Series: signal passes through items one after another")
                            .build(window, cx)
                    })
                    .child("→ Series")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if is_parallel
                                && let Err(e) =
                                    this.edit_fx(track_id, FxEdit::SetParallel(container_id, false))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                div()
                    .id((prefix, container_id.0 as usize * 2 + 1))
                    .px(px(5.0))
                    .py(px(1.0))
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgba(if is_parallel {
                        (ds.cyan << 8) | 0x34
                    } else {
                        0x00000000
                    }))
                    .text_size(px(9.0))
                    .font_weight(if is_parallel {
                        FontWeight::BOLD
                    } else {
                        FontWeight::MEDIUM
                    })
                    .text_color(rgb(if is_parallel { ds.cyan } else { ds.muted }))
                    .tooltip(|window, cx| {
                        Tooltip::new(
                            "Parallel: each item receives the same input and their outputs are summed",
                        )
                        .build(window, cx)
                    })
                    .child("∥ Parallel")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if !is_parallel
                                && let Err(e) =
                                    this.edit_fx(track_id, FxEdit::SetParallel(container_id, true))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    fn render_parallel_mix_controls(
        &self,
        track_id: TrackId,
        parent_id: FxId,
        node: &FxNode,
        id_prefix: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let style = TreeStyle::from(ds);
        let child_id = node.id;
        let mix = node.branch_mix;
        let peak = 10f32.powf(f32::from(BranchMix::MAX) / 200.);
        let fraction = (mix.gain(false) / peak).sqrt();
        let db_label = if mix.db10 == BranchMix::MIN {
            "−∞ dB".to_string()
        } else {
            format!("{:+.1} dB", f32::from(mix.db10) / 10.0)
        };
        let on_set = Rc::new(cx.listener(move |this, &f: &f32, _, cx| {
            let db10 = if f <= 0. {
                BranchMix::MIN
            } else {
                ((200. * (peak * f * f).log10()).round() as i16)
                    .clamp(BranchMix::MIN + 1, BranchMix::MAX)
            };
            let changed = this
                .fx_chain(track_id)
                .and_then(|c| c.find(child_id))
                .is_some_and(|n| n.branch_mix.db10 != db10);
            if changed {
                if let Err(e) =
                    this.edit_fx(track_id, FxEdit::BranchLevel(parent_id, child_id, db10))
                {
                    this.status_message = e;
                }
                cx.notify();
            }
        }));
        let on_reset = Rc::new(cx.listener(move |this, _: &(), _, cx| {
            let _ = this.edit_fx(track_id, FxEdit::BranchLevel(parent_id, child_id, 0));
            cx.notify();
        }));
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .px(px(8.0))
            .py(px(4.0))
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.cyan))
                    .child("Vol"),
            )
            .child(div().flex_1().min_w_0().child(slider_bar(
                style,
                ds.cyan,
                ElementId::from((id_prefix, child_id.0 as usize)),
                fraction,
                on_set,
                on_reset,
            )))
            .child(
                div()
                    .w(px(50.0))
                    .font_family("monospace")
                    .text_size(px(9.5))
                    .text_color(rgb(ds.text))
                    .child(db_label),
            )
            .child(
                div()
                    .id(ElementId::from(format!("{id_prefix}-solo-{}", child_id.0)))
                    .h(px(18.0))
                    .px(px(6.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(3.0))
                    .cursor_pointer()
                    .bg(rgb(if mix.solo { ds.warning } else { ds.panel_dark }))
                    .border_1()
                    .border_color(rgb(if mix.solo {
                        ds.warning
                    } else {
                        ds.frame_border()
                    }))
                    .text_size(px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if mix.solo { ds.bg } else { ds.muted }))
                    .tooltip(|window, cx| Tooltip::new("Solo in parallel").build(window, cx))
                    .child("S")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if let Err(e) =
                                this.edit_fx(track_id, FxEdit::BranchSolo(parent_id, child_id))
                            {
                                this.status_message = e;
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
    }

    fn render_rack_hilo_strip(&self, group_id: TrackId, cx: &mut Context<Self>) -> Div {
        let ds = &self.ds;
        let branches: Vec<_> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, child)| child.parent == Some(group_id))
            .collect();
        div()
            .flex_shrink_0()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(5.0))
            .px(px(10.0))
            .py(px(4.0))
            .bg(rgb(ds.panel_dark))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(ds.cyan))
                    .child("🧵 THREAD:"),
            )
            .children(branches.into_iter().map(|(index, branch)| {
                let id = branch.id;
                let level = self.track_levels.get(index).copied().unwrap_or(75);
                let muted = branch.muted;
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .px(px(6.0))
                    .py(px(2.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_size(px(10.0))
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.text))
                            .child(branch.name.to_string())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.select_track(index, false, false);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(div().text_color(rgb(ds.muted)).child(format!("{level}%")))
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.accent))
                            .child("−")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_track_level(index, level - 5);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(ds.accent))
                            .child("+")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.set_track_level(index, level + 5);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        div()
                            .cursor_pointer()
                            .text_color(rgb(if muted { ds.muted } else { ds.success }))
                            .child(if muted { "OFF" } else { "ON" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    let _ = id;
                                    this.toggle_track_mute(index);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
            }))
    }

    #[allow(clippy::too_many_arguments)]
    fn render_horizontal_device_strip(
        &self,
        track_id: TrackId,
        active_track: Option<&elevate::musical::track::Track>,
        chain: Option<&FxChain>,
        container: Option<&FxNode>,
        nodes: &[FxNode],
        insert_target: FxTarget,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let container_id = container.map(|n| n.id);
        let parallel_parent = container
            .filter(|n| matches!(n.kind, FxKind::ParallelChain { .. }))
            .map(|n| n.id);
        let crossover_hz = match container.map(|n| &n.kind) {
            Some(FxKind::Crossover { hz, .. }) => Some(*hz),
            _ => None,
        };

        let mut strip = div()
            .id("fx-rack-horizontal")
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_x_scroll()
            .p(px(8.0))
            .flex()
            .items_stretch()
            .gap(px(6.0));

        // 1. Instrument summary card at the start if we are at the root of a track with an instrument
        if container_id.is_none()
            && let Some(track) = active_track
            && let Some(inst_id) = track.instrument
        {
            let inst_name = if self.is_vst_id(inst_id) {
                self.vst_name(inst_id).to_string()
            } else if self.is_sampler_id(inst_id) {
                format!("Hay Sampler · {}", self.sampler.name())
            } else if self.is_synth_id(inst_id) {
                format!("Hay Synth · {}", self.synth_name(inst_id))
            } else {
                format!("Hay Piano · {}", self.instrument.active_name())
            };
            let inst_track = track.id;
            let inst_card = div()
                .w(px(195.0))
                .h_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .justify_between()
                .overflow_hidden()
                .rounded(px(ds.radius_md))
                .bg(machined_fill(ds, ds.panel))
                .border_1()
                .border_color(rgb(ds.module_border()))
                .shadow(panel_shadow(ds))
                .child(
                    div()
                        .h(px(26.0))
                        .px(px(8.0))
                        .flex()
                        .items_center()
                        .justify_between()
                        .bg(rgb(ds.panel_dark))
                        .border_b_1()
                        .border_color(rgb(ds.module_border()))
                        .child(
                            div()
                                .text_size(px(10.0))
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(ds.accent))
                                .child("INSTRUMENT"),
                        )
                        .child(led_dot(ds.accent, 5.0, true)),
                )
                .child(
                    div()
                        .flex_1()
                        .p(px(10.0))
                        .flex()
                        .flex_col()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
                                .child(inst_name),
                        )
                        .child(
                            flat_control(ds, true, ds.accent)
                                .id("fx-rack-open-instrument")
                                .h(px(24.0))
                                .px(px(8.0))
                                .justify_center()
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.5))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.text))
                                .child("Open editor →")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.open_track_instrument(inst_track);
                                        if !this.vst_selected() {
                                            this.workspace_focus.bottom_tab = BottomTab::Instrument;
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        ),
                );
            strip = strip.child(inst_card).child(signal_separator(ds, false));
        }

        // 2. Horizontal cards for each FX or tree container
        for (index, node) in nodes.iter().enumerate() {
            if index > 0 {
                strip = strip.child(signal_separator(ds, parallel_parent.is_some()));
            }
            let band_label = crossover_hz.map(|hz| {
                if index == 0 {
                    format!("Low · < {hz} Hz")
                } else {
                    format!("High · > {hz} Hz")
                }
            });
            strip = strip.child(self.render_fx_device_card(
                track_id,
                chain,
                nodes,
                index,
                node,
                parallel_parent,
                band_label,
                cx,
            ));
        }

        // 3. Inline LFO card when open
        if self.lfo_ui.open {
            if !nodes.is_empty() {
                strip = strip.child(signal_separator(ds, false));
            }
            strip = strip.child(
                device_card(ds, true, true)
                    .w(px(540.0))
                    .id("fx-rack-lfo-card")
                    .overflow_y_scroll()
                    .child(self.render_modulator_dock_panel(cx)),
            );
        }

        // 4. Trailing quick "+ Add FX" card (not applicable at the fixed root of a 2-band Crossover)
        if crossover_hz.is_none() {
            if !nodes.is_empty() || self.lfo_ui.open {
                strip = strip.child(signal_separator(ds, parallel_parent.is_some()));
            }
            strip = strip.child(self.render_fx_quick_add_card(track_id, insert_target, cx));
        }
        strip
    }

    #[allow(clippy::too_many_arguments)]
    fn render_fx_device_card(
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

        let header = div()
            .h(px(28.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(7.0))
            .bg(rgb(if selected {
                blend_color(ds.panel, ds.accent, 14)
            } else {
                ds.panel
            }))
            .border_b_1()
            .border_color(rgb(if selected {
                ds.accent
            } else {
                ds.module_border()
            }))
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
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(if node.enabled { ds.text } else { ds.muted }))
                    .child(node.name.clone()),
            )
            .when(is_mode_container, |bar| {
                bar.child(self.render_container_mode_switch(
                    track_id,
                    id,
                    is_parallel_container,
                    "fx-card-mode",
                    cx,
                ))
            })
            .when(!kind_badge.is_empty(), |bar| {
                bar.child(
                    div()
                        .px(px(4.0))
                        .py(px(1.0))
                        .rounded(px(3.0))
                        .bg(rgb(ds.panel_dark))
                        .text_size(px(9.0))
                        .text_color(rgb(ds.muted))
                        .child(kind_badge),
                )
            })
            .when_some(prev_id.filter(|_| !locked_band), |bar, target_id| {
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
            })
            .when_some(next_id.filter(|_| !locked_band), |bar, target_id| {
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
            })
            .when(is_container, |bar| {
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
            .when(is_vst, |bar| {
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
            .child(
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

        let inner_body: AnyElement = if self.lua_components.instances.contains_key(&id) {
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
            super::lua_component::knobs::render_generic_gain_controls(
                self, ds, track_id, id, gain, cx,
            )
            .child(
                flat_control(ds, false, ds.accent)
                    .id(("fx-edit-params", id.0 as usize))
                    .h(px(22.0))
                    .px(px(8.0))
                    .justify_center()
                    .rounded(px(ds.radius_sm))
                    .text_xs()
                    .text_color(rgb(ds.accent))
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
                    cx.notify();
                }),
            )
            .child(header)
            .when_some(band_label, |card, label| {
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
            .when_some(parallel_parent, |card, parent_id| {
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

    /// The container itself renders its editable tree inline (without an intermediate "Branch" layer).
    fn render_container_tree_body(
        &self,
        track_id: TrackId,
        chain: Option<&FxChain>,
        container: &FxNode,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let container_id = container.id;
        let container_target = FxTarget {
            track: track_id,
            node: Some(container_id),
        };
        let is_crossover = matches!(container.kind, FxKind::Crossover { .. });
        let is_parallel = matches!(container.kind, FxKind::ParallelChain { .. });
        let children = container.children().unwrap_or(&[]);

        let hint = if let FxKind::Crossover { hz, .. } = &container.kind {
            format!("Splits into low (< {hz} Hz) and high (> {hz} Hz)")
        } else if is_parallel {
            "Parallel · each item receives the same input and sums its output".to_string()
        } else {
            "Series · signal flows through items from top to bottom".to_string()
        };

        let mut tree_col = div().flex().flex_col().gap(px(3.0));
        if children.is_empty() {
            tree_col = tree_col.child(
                div()
                    .px(px(8.0))
                    .py(px(10.0))
                    .rounded(px(ds.radius_sm))
                    .bg(rgb(ds.panel))
                    .border_1()
                    .border_color(rgb(ds.frame_border()))
                    .text_xs()
                    .text_color(rgb(ds.muted))
                    .child("Empty container · add effects or drag FX here"),
            );
        } else {
            self.append_container_tree_rows(
                &mut tree_col,
                track_id,
                chain,
                container,
                children,
                0,
                cx,
            );
        }

        div()
            .p(px(8.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(9.5))
                    .text_color(rgb(if is_parallel { ds.cyan } else { ds.muted }))
                    .child(hint),
            )
            .child(tree_col)
            .child(
                div()
                    .pt(px(4.0))
                    .border_t_1()
                    .border_color(rgb(ds.frame_border()))
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(4.0))
                    .when(!is_crossover, |row| {
                        row.child(
                            flat_control(ds, false, ds.accent)
                                .id(("fx-ct-add-fx", container_id.0 as usize))
                                .h(px(22.0))
                                .px(px(8.0))
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(ds.accent))
                                .child("+ FX")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.open_fx_palette(container_target);
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                        .child(
                            flat_control(ds, false, ds.cyan)
                                .id(("fx-ct-add-sub", container_id.0 as usize))
                                .h(px(22.0))
                                .px(px(7.0))
                                .rounded(px(ds.radius_sm))
                                .text_size(px(10.0))
                                .text_color(rgb(ds.text))
                                .child("+ Container")
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        if let Err(e) =
                                            this.execute_fx_at(container_target, "fx.container")
                                        {
                                            this.status_message = e;
                                        }
                                        cx.stop_propagation();
                                        cx.notify();
                                    }),
                                ),
                        )
                    })
                    .child(
                        flat_control(ds, false, ds.cyan)
                            .id(("fx-enter-btn", container_id.0 as usize))
                            .h(px(22.0))
                            .px(px(8.0))
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .text_color(rgb(ds.cyan))
                            .child(format!("Expand ({}) ›", children.len()))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.fx.rack_container = Some((track_id, container_id));
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn append_container_tree_rows(
        &self,
        out: &mut Div,
        track_id: TrackId,
        chain: Option<&FxChain>,
        parent: &FxNode,
        children: &[FxNode],
        depth: usize,
        cx: &mut Context<Self>,
    ) {
        let ds = &self.ds;
        let parent_id = parent.id;
        let parent_parallel = matches!(parent.kind, FxKind::ParallelChain { .. });
        let parent_crossover = matches!(parent.kind, FxKind::Crossover { .. });
        let style = TreeStyle::from(ds);

        for (idx, child) in children.iter().enumerate() {
            let child_id = child.id;
            let child_target = FxTarget {
                track: track_id,
                node: Some(child_id),
            };
            let selected = self.fx.current.is_some_and(|c| c.node == Some(child_id));
            let is_sub_container = child.children().is_some();
            let locked_band = chain.is_some_and(|c| is_crossover_band(c.nodes(), child_id));
            let is_mode_sub = !locked_band
                && matches!(
                    child.kind,
                    FxKind::SerialChain { .. } | FxKind::ParallelChain { .. }
                );
            let sub_parallel = matches!(child.kind, FxKind::ParallelChain { .. });
            let is_vst = matches!(
                child.kind,
                FxKind::Effect {
                    plugin_id: TrackDevice::Vst3 { .. },
                    ..
                }
            );
            let glyph = if parent_crossover {
                if idx == 0 { "Lo" } else { "Hi" }
            } else if parent_parallel {
                "∥"
            } else {
                "→"
            };
            let drag = FxDrag {
                track: track_id,
                node: child_id,
                label: child.name.clone(),
                style,
            };
            let drop_color = if is_sub_container { ds.cyan } else { ds.accent };

            let row = div()
                .id(("fx-tree-row", child_id.0 as usize))
                .flex()
                .items_center()
                .gap(px(4.0))
                .pl(px(6.0 + depth as f32 * 12.0))
                .pr(px(5.0))
                .py(px(4.0))
                .rounded(px(ds.radius_sm))
                .bg(rgb(if selected {
                    blend_color(ds.panel, ds.accent, 18)
                } else {
                    ds.panel
                }))
                .border_1()
                .border_color(rgb(if selected {
                    ds.accent
                } else {
                    ds.frame_border()
                }))
                .cursor_pointer()
                .on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
                .drag_over::<FxDrag>(move |s, _, _, _| s.border_color(rgb(drop_color)))
                .on_drop(cx.listener(move |this, drag: &FxDrag, _, cx| {
                    let valid = this
                        .fx_chain(track_id)
                        .is_some_and(|c| accepts_card_drop(c, drag, track_id, Some(child_id)));
                    if valid && drag.node != child_id {
                        let place = if is_sub_container {
                            FxPlacement::Inside(Some(child_id))
                        } else {
                            FxPlacement::After(child_id)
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
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.fx.current = Some(child_target);
                        this.fx.select_request = Some(child_target);
                        if event.click_count >= 2 {
                            if is_sub_container {
                                this.fx.rack_container = Some((track_id, child_id));
                            } else {
                                this.fx.rack_container = Some((track_id, parent_id));
                            }
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.open_fx_menu(child_target, event.position);
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
                .child(
                    div()
                        .text_size(px(9.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if parent_parallel || parent_crossover {
                            ds.cyan
                        } else {
                            ds.muted
                        }))
                        .child(glyph),
                )
                .child(
                    div()
                        .id(("fx-ct-pwr", child_id.0 as usize))
                        .w(px(14.0))
                        .h(px(14.0))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(led_dot(
                            if child.enabled { ds.success } else { ds.muted },
                            5.0,
                            child.enabled,
                        ))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let _ = this.edit_fx(track_id, FxEdit::Toggle(child_id));
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(10.5))
                        .font_weight(if is_sub_container {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if child.enabled { ds.text } else { ds.muted }))
                        .child(child.name.clone()),
                )
                .when(is_mode_sub, |row_el| {
                    row_el.child(
                        div()
                            .id(("fx-ct-submode", child_id.0 as usize))
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded(px(3.0))
                            .bg(rgba(if sub_parallel {
                                (ds.cyan << 8) | 0x2c
                            } else {
                                (ds.accent << 8) | 0x22
                            }))
                            .text_size(px(9.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(if sub_parallel { ds.cyan } else { ds.accent }))
                            .tooltip(|window, cx| {
                                Tooltip::new("Toggle subcontainer mode (Series / Parallel)")
                                    .build(window, cx)
                            })
                            .child(if sub_parallel { "∥ Par" } else { "→ Ser" })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if let Err(e) = this.edit_fx(
                                        track_id,
                                        FxEdit::SetParallel(child_id, !sub_parallel),
                                    ) {
                                        this.status_message = e;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                })
                .when(
                    is_sub_container && !matches!(child.kind, FxKind::Crossover { .. }),
                    |row_el| {
                        row_el.child(
                            card_icon_btn(
                                ds,
                                ("fx-ct-subadd", child_id.0 as usize),
                                "+",
                                "Add FX inside",
                                ds.accent,
                            )
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.open_fx_palette(child_target);
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                        )
                    },
                )
                .when(is_vst, |row_el| {
                    row_el.child(
                        card_icon_btn(
                            ds,
                            ("fx-ct-gui", child_id.0 as usize),
                            "GUI",
                            "Open VST3",
                            ds.cyan,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                let _ = this.execute_fx_at(child_target, "fx.parameters");
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                })
                .child(
                    card_icon_btn(
                        ds,
                        ("fx-ct-open", child_id.0 as usize),
                        "›",
                        if is_sub_container {
                            "Expand container"
                        } else {
                            "View full card"
                        },
                        ds.cyan,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.fx.current = Some(child_target);
                            this.fx.rack_container = Some((
                                track_id,
                                if is_sub_container {
                                    child_id
                                } else {
                                    parent_id
                                },
                            ));
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
                .when(!locked_band, |row_el| {
                    row_el.child(
                        card_icon_btn(
                            ds,
                            ("fx-ct-del", child_id.0 as usize),
                            "×",
                            "Remove",
                            ds.danger,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                if let Err(e) = this.edit_fx(track_id, FxEdit::Remove(child_id)) {
                                    this.status_message = e;
                                }
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                    )
                });

            let mut item_box = div().flex().flex_col().child(row);
            if parent_parallel {
                item_box = item_box.child(div().pl(px(12.0 + depth as f32 * 12.0)).child(
                    self.render_parallel_mix_controls(
                        track_id,
                        parent_id,
                        child,
                        "fx-tree-mix",
                        cx,
                    ),
                ));
            }
            *out = std::mem::replace(out, div()).child(item_box);

            if let Some(grandchildren) = child.children()
                && !grandchildren.is_empty()
            {
                self.append_container_tree_rows(
                    out,
                    track_id,
                    chain,
                    child,
                    grandchildren,
                    depth + 1,
                    cx,
                );
            }
        }
    }

    fn render_fx_quick_add_card(
        &self,
        track_id: TrackId,
        target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let can_add = track_id == MASTER_TRACK_ID || !self.tracks.is_empty();
        div()
            .w(px(228.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .justify_between()
            .p(px(10.0))
            .rounded(px(ds.radius_md))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(ds.module_border()))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(10.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(ds.muted))
                            .child("+ ADD EFFECT"),
                    )
                    .child(
                        div().flex().flex_wrap().gap(px(4.0)).children(
                            QUICK_FX
                                .iter()
                                .enumerate()
                                .map(|(idx, &(label, catalog_id))| {
                                    flat_control(ds, false, ds.accent)
                                        .id(("quick-fx", idx))
                                        .h(px(22.0))
                                        .px(px(7.0))
                                        .rounded(px(ds.radius_sm))
                                        .text_size(px(10.0))
                                        .text_color(rgb(if can_add { ds.text } else { ds.muted }))
                                        .child(label)
                                        .on_mouse_down(
                                            MouseButton::Left,
                                            cx.listener(move |this, _, _, cx| {
                                                if !can_add {
                                                    this.status_message =
                                                        "Create or select a track first".into();
                                                } else if let Err(e) =
                                                    this.insert_fx(target, catalog_id)
                                                {
                                                    this.status_message = e;
                                                }
                                                cx.stop_propagation();
                                                cx.notify();
                                            }),
                                        )
                                }),
                        ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        flat_control(ds, false, ds.cyan)
                            .id("quick-fx-container")
                            .h(px(24.0))
                            .px(px(8.0))
                            .justify_center()
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.cyan))
                            .child("+ Container (Series / Parallel)")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if !can_add {
                                        this.status_message =
                                            "Create or select a track first".into();
                                    } else if let Err(e) =
                                        this.execute_fx_at(target, "fx.container")
                                    {
                                        this.status_message = e;
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        flat_control(ds, true, ds.accent)
                            .id("quick-fx-palette")
                            .h(px(26.0))
                            .px(px(8.0))
                            .justify_center()
                            .rounded(px(ds.radius_sm))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(ds.text))
                            .child("Browser / VST3 [+]")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if !can_add {
                                        this.status_message =
                                            "Create or select a track first".into();
                                    } else {
                                        this.open_fx_palette(target);
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    ),
            )
    }
}

fn signal_separator(ds: &DesignSystem, parallel: bool) -> Div {
    div()
        .w(px(14.0))
        .h_full()
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .font_weight(if parallel {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        })
        .text_color(rgb(if parallel { ds.cyan } else { ds.muted }))
        .child(if parallel { "∥" } else { "→" })
}

fn card_icon_btn(
    _ds: &DesignSystem,
    id: impl Into<gpui::ElementId>,
    label: &'static str,
    tip: &'static str,
    color: u32,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.0))
        .cursor_pointer()
        .text_size(px(9.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(color))
        .hover(move |s| s.bg(rgba((color << 8) | 0x26)))
        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
        .child(label)
}

impl DawApp {
    fn render_fx_chain_preset_bar(
        &self,
        track_id: elevate::musical::track::TrackId,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let (is_b, has_b) = self.fx_ab_state(track_id);
        let ab_color = if is_b { ds.warning } else { ds.cyan };
        let ab_label = if is_b { "A/[B]" } else { "[A]/B" };
        let ab_tip: gpui::SharedString = if has_b {
            "A/B Compare FX chain (click: switch · right-click: overwrite slot B)".into()
        } else {
            "Snapshot & A/B Compare FX chain (click: clone A→B & switch)".into()
        };
        let latency_samples = self
            .player
            .as_ref()
            .map_or(0, |p| p.track_latency_samples(track_id));
        let rate = self
            .settings
            .audio
            .saved
            .sample_rate
            .unwrap_or(48_000)
            .max(1);
        let pdc_ms = latency_samples as f64 / f64::from(rate) * 1000.0;
        let pdc_tip: gpui::SharedString =
            format!("Track PDC latency: {pdc_ms:.1} ms ({latency_samples} samples @ {rate} Hz)")
                .into();
        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(
                flat_control(ds, is_b || has_b, ab_color)
                    .id("fx-rack-ab-toggle")
                    .h(px(22.0))
                    .px(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if is_b || has_b { ab_color } else { ds.muted }))
                    .tooltip(move |window, cx| Tooltip::new(ab_tip.clone()).build(window, cx))
                    .child(ab_label)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_fx_ab(track_id, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.copy_fx_to_ab(track_id);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, false, ds.accent)
                    .id("fx-rack-preset-save")
                    .h(px(22.0))
                    .px(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(ds.text))
                    .tooltip(|window, cx| {
                        Tooltip::new("Save FX chain preset (.haychain)").build(window, cx)
                    })
                    .child("Save")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.save_fx_chain_preset_dialog(track_id, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .child(
                flat_control(ds, false, ds.accent)
                    .id("fx-rack-preset-load")
                    .h(px(22.0))
                    .px(px(6.0))
                    .rounded(px(ds.radius_sm))
                    .text_size(px(10.0))
                    .text_color(rgb(ds.text))
                    .tooltip(|window, cx| {
                        Tooltip::new("Load FX chain preset (.haychain)").build(window, cx)
                    })
                    .child("Load")
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.load_fx_chain_preset_dialog(track_id, cx);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            )
            .when(latency_samples > 0, |row| {
                row.child(
                    div()
                        .id("fx-rack-pdc-pill")
                        .px(px(6.0))
                        .py(px(2.0))
                        .rounded(px(ds.radius_sm))
                        .bg(rgb(ds.panel_dark))
                        .font_family("monospace")
                        .text_size(px(9.5))
                        .text_color(rgb(ds.warning))
                        .tooltip(move |window, cx| Tooltip::new(pdc_tip.clone()).build(window, cx))
                        .child(format!("{pdc_ms:.1}ms PDC")),
                )
            })
    }
}
