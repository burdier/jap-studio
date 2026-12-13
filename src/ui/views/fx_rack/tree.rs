//! Inline children of serial, parallel and crossover containers.
use super::*;

impl DawApp {
    /// The container itself renders its editable tree inline (without an intermediate "Branch" layer).
    pub(super) fn render_container_tree_body(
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
}
