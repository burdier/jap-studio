//! Resolve the active chain once for rack navigation, tree details and device cards.
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::{badge_tag, choice_button, choice_control, flat_control, led_dot, panel_shadow},
        device_layout::{
            DEVICE_MAX_H, DeviceWidth, SIDECHAIN_WING_W, device_header, device_scroll_body,
            device_shell, device_stack_body,
        },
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
mod controls;
mod device;
mod levels;
mod pagination;
mod patch;
mod ports;
mod presets;
mod reorder;
mod strip;
mod thread;
mod toolbar;
mod tree;

use controls::card_icon_btn;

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

fn device_card(ds: &DesignSystem, width_px: f32, selected: bool, enabled: bool) -> Div {
    device_shell(ds, width_px, selected, enabled)
}

impl DawApp {
    pub(in crate::ui) fn render_fx_rack(&self, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let ds = &self.ds;
        let master = self.fx.master_focus;
        let active_track = (!master)
            .then(|| self.tracks.get(self.cursor_row))
            .flatten();
        let track_id = active_track.map_or(MASTER_TRACK_ID, |track| track.id);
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
        let top_bar = self.rack_toolbar(active_track, chain, container, &path, insert_target, cx);
        let body: AnyElement = if let (Some(editor), Some(chain)) = (
            self.fx.ports.as_ref().filter(|e| e.track == track_id),
            chain,
        ) {
            if editor.lab
                && active_track.and_then(|t| t.instrument) == Some(self.active_synth_id)
                && self.is_lab440(self.active_synth_id)
            {
                self.render_synth_host(true, cx).into_any_element()
            } else {
                self.port_view(editor, chain, cx).into_any_element()
            }
        } else if self.fx.rack_tree_mode {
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
                    self.wrap_fx_rack_scrollbars(
                        div()
                            .id("fx-tree-detail-scroll")
                            .flex_1()
                            .min_h_0()
                            .min_w_0()
                            .overflow_scroll()
                            .track_scroll(&self.fx.rack_scroll)
                            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _, cx| {
                                this.scroll_fx_rack(event);
                                cx.stop_propagation();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex()
                                    .items_start()
                                    .gap(px(6.0))
                                    .flex_shrink_0()
                                    .when_some(lua_component, |row, target| {
                                        let w = target
                                            .node
                                            .and_then(|nid| {
                                                self.fx_node(target)
                                                    .map(|n| (nid, self.fx_device_card_width(n)))
                                            })
                                            .map_or(DeviceWidth::Compact.px(), |(_, w)| w);
                                        row.child(
                                            device_card(ds, w, true, true)
                                                .id("fx-tree-lua-detail")
                                                .overflow_y_scroll()
                                                .child(
                                                    self.render_lua_component_controls(target, cx),
                                                ),
                                        )
                                    })
                                    .when_some(vst3_fx, |row, target| {
                                        let w = self
                                            .fx_node(target)
                                            .map_or(DeviceWidth::CompactNarrow.px(), |n| {
                                                self.fx_device_card_width(n)
                                            });
                                        row.child(
                                            device_card(ds, w, true, true)
                                                .child(self.render_vst3_fx_controls(target, cx)),
                                        )
                                    })
                                    .when_some(cabinet, |row, cab| {
                                        row.child(
                                            device_card(ds, DeviceWidth::Medium.px(), true, true)
                                                .id("fx-tree-cab-detail")
                                                .overflow_y_scroll()
                                                .child(cab),
                                        )
                                    })
                                    .when(analyzers, |row| {
                                        row.child(
                                            device_card(ds, DeviceWidth::Medium.px(), false, true)
                                                .id("fx-tree-analyzers-detail")
                                                .overflow_y_scroll()
                                                .child(self.render_fx_analyzers(cx)),
                                        )
                                    })
                                    .when(self.lfo_ui.open, |row| {
                                        row.child(
                                            device_card(
                                                ds,
                                                self.modulator_card_width(),
                                                self.lfo_map_armed(),
                                                true,
                                            )
                                            .id("fx-tree-lfo-detail")
                                            .child(self.render_modulator_dock_panel(cx)),
                                        )
                                    }),
                            )
                            .into_any_element(),
                        cx,
                    ),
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
            .when_some(chain.filter(|_| self.fx.show_levels), |v, c| {
                v.child(self.rack_levels(track_id, c, cx))
            })
            .when_some(active_track.filter(|t| t.hilo.is_some()), |rack, group| {
                rack.child(self.render_rack_hilo_strip(group.id, cx))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .min_w_0()
                    .when_some(
                        self.fx.thread.as_ref().filter(|d| d.owner == track_id),
                        |row, draft| row.child(self.thread_card(draft, cx)),
                    )
                    .child(body),
            )
    }
}
