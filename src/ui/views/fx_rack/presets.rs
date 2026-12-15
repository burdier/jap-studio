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
