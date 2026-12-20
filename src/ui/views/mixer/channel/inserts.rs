//! Mixer insert rows share live warnings with the FX rack.
use super::*;
impl DawApp {
    pub(super) fn render_fx_inserts_block(
        &self,
        channel: &Channel,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let owner = fx_owner_track_id(channel.target)?;
        let ds = &self.ds;
        let overflow = channel.fx_inserts.len().saturating_sub(4);
        let mut block = div().flex().flex_col().gap(px(2.0)).px(px(4.0)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .id(("mixer-fx-header", owner.0 as usize))
                        .cursor_pointer()
                        .text_size(px(8.5))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(if channel.fx_inserts.is_empty() {
                            ds.muted
                        } else {
                            ds.cyan
                        }))
                        .tooltip(|window, cx| Tooltip::new("Open FX Rack").build(window, cx))
                        .child(if channel.fx_inserts.is_empty() {
                            "FX".to_string()
                        } else {
                            format!("FX ({})", channel.fx_inserts.len())
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.show_track_fx_for(owner);
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                )
                .child(
                    div()
                        .id(("mixer-fx-add", owner.0 as usize))
                        .px(px(4.0))
                        .rounded(px(2.5))
                        .bg(rgb(ds.panel_dark))
                        .border_1()
                        .border_color(rgba((ds.accent << 8) | 0x44))
                        .cursor_pointer()
                        .text_size(px(9.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(ds.accent))
                        .tooltip(|window, cx| {
                            Tooltip::new("Add FX insert to channel").build(window, cx)
                        })
                        .child("+")
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.open_fx_palette(crate::ui::fx::FxTarget {
                                    track: owner,
                                    node: None,
                                });
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        ),
                ),
        );
        for insert in channel.fx_inserts.iter().take(4) {
            block = block.child(self.render_fx_insert_row(owner, insert, cx));
        }
        if overflow > 0 {
            block = block.child(
                div()
                    .id(("mixer-fx-more", owner.0 as usize))
                    .px(px(4.0))
                    .rounded(px(2.5))
                    .cursor_pointer()
                    .text_size(px(8.5))
                    .text_color(rgb(ds.muted))
                    .child(format!("+{overflow} more…"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.show_track_fx_for(owner);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        Some(block)
    }

    fn render_fx_insert_row(
        &self,
        owner: elevate::musical::track::TrackId,
        insert: &ChannelFxInsert,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let ds = &self.ds;
        let node_id = insert.id;
        let enabled = insert.enabled;
        let over = enabled
            && self
                .fx
                .levels
                .get(&owner)
                .and_then(|b| b.devices.get(&node_id))
                .is_some_and(|s| {
                    let (i, o) = s.read();
                    i.max().max(o.max()) >= 1.
                });
        let accent = if over {
            ds.danger
        } else if enabled {
            ds.success
        } else {
            ds.muted
        };
        let tip = format!("{} · click: open FX · dot/right-click: bypass", insert.name);
        div()
            .id(("mixer-fx-slot", node_id.0 as usize))
            .w_full()
            .h(px(15.0))
            .px(px(3.0))
            .rounded(px(2.5))
            .bg(rgb(ds.panel_dark))
            .border_1()
            .border_color(rgba((accent << 8) | if enabled { 0x66 } else { 0x22 }))
            .flex()
            .items_center()
            .gap(px(3.0))
            .cursor_pointer()
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            .child(
                div()
                    .id(("mixer-fx-bypass", node_id.0 as usize))
                    .w(px(8.0))
                    .h(px(12.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(led_dot(accent, 4.5, enabled))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.toggle_fx_bypass(crate::ui::fx::FxTarget {
                                track: owner,
                                node: Some(node_id),
                            });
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
                    .text_size(px(8.5))
                    .text_color(rgb(if enabled { ds.text } else { ds.muted }))
                    .child(if over {
                        format!("! {}", insert.name)
                    } else {
                        insert.name.to_string()
                    }),
            )
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.open_fx_from_mixer(owner, node_id, window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    this.toggle_fx_bypass(crate::ui::fx::FxTarget {
                        track: owner,
                        node: Some(node_id),
                    });
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
    }
}
