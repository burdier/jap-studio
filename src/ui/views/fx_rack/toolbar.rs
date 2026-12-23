//! Rack navigation, insert actions and modulation toggles.
use super::*;

const MAP_AMBER: u32 = 0xf59e0b;
impl DawApp {
    pub(super) fn rack_toolbar(
        &self,
        active_track: Option<&elevate::musical::track::Track>,
        chain: Option<&FxChain>,
        container: Option<&FxNode>,
        path: &[FxId],
        insert_target: FxTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let track_id = insert_target.track;
        let container_id = insert_target.node;
        let ds = &self.ds;
        let lab_id = active_track
            .and_then(|t| t.instrument)
            .filter(|&id| self.is_lab440(id));
        let ports = self.fx.ports.as_ref().is_some_and(|e| e.track == track_id);
        let master = self.fx.master_focus;
        let has_tracks = !self.tracks.is_empty();
        let owner_label = if master {
            "Master Bus".to_string()
        } else if let Some(track) = active_track {
            format!("Track {} · {}", self.cursor_row + 1, track.name)
        } else {
            "No track".to_string()
        };
        let parent_container = path.iter().rev().nth(1).copied();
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

        div()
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
            .border_color(rgb(ds.frame_border()))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(5.0))
                    .when(has_tracks, |row| {
                        row.child(
                            choice_control(ds, !master, ds.accent)
                                .id("fx-owner-track")
                                .h(px(22.0))
                                .px(px(8.0))
                                .gap(px(4.0))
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
                        choice_control(ds, master, ds.cyan)
                            .id("fx-owner-master")
                            .h(px(22.0))
                            .px(px(8.0))
                            .gap(px(4.0))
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
                    .child(self.rack_levels_switch(track_id, cx))
                    .when_some(breadcrumb, |row, trail| {
                        let back_accent = ds.cyan;
                        row.child(
                            choice_control(ds, false, ds.cyan)
                                .id("fx-rack-back")
                                .h(px(22.0))
                                .px(px(7.0))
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
                        row.child(div().text_size(px(10.0)).text_color(rgb(ds.muted)).child(
                            format!(
                                "{owner_label} · {} FX",
                                chain.map_or(0, |c| c.nodes().len())
                            ),
                        ))
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(5.0))
                    .child(
                        choice_control(ds, true, ds.accent)
                            .id("fx-rack-add-palette")
                            .h(px(22.0))
                            .px(px(9.0))
                            .text_size(px(10.5))
                            .font_weight(FontWeight::SEMIBOLD)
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
                                choice_button(ds, "+ Container", false, ds.cyan)
                                    .id("fx-rack-add-container")
                                    .tooltip(|window, cx| {
                                        Tooltip::new(
                                            "Add container (tree with Series or Parallel mode)",
                                        )
                                        .build(window, cx)
                                    })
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
                    .when_some(
                        active_track.filter(|t| {
                            t.instrument.is_some()
                                || t.kind == elevate::musical::track::TrackKind::Group
                        }),
                        |bar, track| bar.child(self.thread_button(track, cx)),
                    )
                    .child(
                        choice_control(ds, lfo_open || lfo_armed, lfo_accent)
                            .id("fx-rack-toggle-lfo")
                            .h(px(22.0))
                            .px(px(7.0))
                            .gap(px(4.0))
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
                        choice_control(ds, env_open || env_armed, env_accent)
                            .id("fx-rack-toggle-env")
                            .h(px(22.0))
                            .px(px(7.0))
                            .gap(px(4.0))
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
                        choice_button(ds, "Rack →", !ports && !self.fx.rack_tree_mode, ds.accent)
                            .id("fx-mode-horizontal")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.fx.ports = None;
                                    this.fx.rack_tree_mode = false;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        choice_button(ds, "Tree", self.fx.rack_tree_mode, ds.accent)
                            .id("fx-mode-tree")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.fx.ports = None;
                                    this.fx.rack_tree_mode = true;
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        choice_button(ds, self.tr("ports.title"), ports, ds.cyan)
                            .id("fx-mode-ports")
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    if ports {
                                        this.fx.ports = None;
                                    } else {
                                        this.port_action(
                                            track_id,
                                            crate::ui::fx::wires::Action::Open,
                                        );
                                        if let Some(id) = lab_id {
                                            this.activate_synth(id);
                                            this.synth_ui.lab_tab =
                                                crate::ui::synth::LabTab::Cables;
                                            if let Some(editor) = &mut this.fx.ports {
                                                editor.lab = true;
                                            }
                                        }
                                    }
                                    cx.stop_propagation();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(self.render_fx_chain_preset_bar(track_id, cx)),
            )
    }
}
