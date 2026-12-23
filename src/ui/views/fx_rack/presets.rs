//! Chain presets, latency and A/B comparison.
use super::*;

impl DawApp {
    pub(super) fn render_fx_chain_preset_bar(
        &self,
        track_id: elevate::musical::track::TrackId,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let (is_b, has_b) = self.fx_ab_state(track_id);
        let ab_color = if is_b { ds.warning } else { ds.cyan };
        let ab_label = if is_b { "A/[B]" } else { "[A]/B" };
        let ab_tip: gpui::SharedString = if has_b {
            let other = if is_b { "A" } else { "B" };
            format!("A/B Compare FX chain (click: switch · right-click: overwrite slot {other})")
                .into()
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
        let node_ids: Vec<FxId> = self
            .fx_chain(track_id)
            .map(|c| c.nodes().iter().map(|n| n.id).collect())
            .unwrap_or_default();
        let all_folded = !node_ids.is_empty()
            && node_ids
                .iter()
                .all(|id| self.fx.collapsed_cards.contains(id));

        div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .when(!node_ids.is_empty(), |row| {
                let ids = node_ids.clone();
                row.child(
                    choice_button(
                        ds,
                        if all_folded { "⊞ Expand" } else { "⊟ Fold" },
                        all_folded,
                        ds.accent,
                    )
                    .id("fx-rack-fold-all")
                    .tooltip(|window, cx| {
                        Tooltip::new("Collapse or expand all FX cards on this track")
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            if all_folded {
                                for id in &ids {
                                    this.fx.collapsed_cards.remove(id);
                                }
                            } else {
                                for id in &ids {
                                    this.fx.collapsed_cards.insert(*id);
                                }
                            }
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
                )
            })
            .child(
                choice_button(ds, ab_label, is_b || has_b, ab_color)
                    .id("fx-rack-ab-toggle")
                    .tooltip(move |window, cx| Tooltip::new(ab_tip.clone()).build(window, cx))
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
                choice_button(ds, "Save", false, ds.accent)
                    .id("fx-rack-preset-save")
                    .tooltip(|window, cx| {
                        Tooltip::new("Save FX chain preset (.haychain)").build(window, cx)
                    })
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
                choice_button(ds, "Load", false, ds.accent)
                    .id("fx-rack-preset-load")
                    .tooltip(|window, cx| {
                        Tooltip::new("Load FX chain preset (.haychain)").build(window, cx)
                    })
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
                    badge_tag(ds, format!("{pdc_ms:.1}ms PDC"), ds.warning)
                        .id("fx-rack-pdc-pill")
                        .tooltip(move |window, cx| Tooltip::new(pdc_tip.clone()).build(window, cx)),
                )
            })
    }
}
