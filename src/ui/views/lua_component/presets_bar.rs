//! Factory preset selector bar and collapsed-strip primary `fx_knob` for native Hay FX cards.
use super::knobs::render_lua_control_knob;
use crate::ui::{
    DawApp,
    components::button::{badge_tag, choice_button},
    fx::device_presets::{presets_for_device, primary_strip_control_id},
};
use elevate::musical::{
    fx::{FxId, FxKind, FxNode},
    track::TrackId,
};
use gpui::{Context, Div, FontWeight, MouseButton, div, prelude::*, px, rgb};

impl DawApp {
    pub(in crate::ui::views) fn render_fx_preset_strip(
        &self,
        track_id: TrackId,
        fx_id: FxId,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let comp = self.lua_components.instances.get(&fx_id)?;
        let desc_id = comp.descriptor().id.as_str();
        let presets = presets_for_device(desc_id);
        if presets.is_empty() {
            return None;
        }
        let ds = &self.ds;
        let active_name = self.fx.active_device_preset.get(&fx_id).copied();

        let mut bar = div()
            .w_full()
            .flex_shrink_0()
            .px(px(7.0))
            .py(px(3.5))
            .bg(rgb(ds.panel))
            .border_b_1()
            .border_color(rgb(ds.frame_border()))
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(3.5))
            .child(
                div()
                    .text_size(px(8.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(ds.muted))
                    .mr(px(2.0))
                    .child("PRESET"),
            );

        for (idx, preset) in presets.iter().enumerate() {
            let is_active = active_name == Some(preset.name);
            let preset_copy = *preset;
            bar = bar.child(
                choice_button(ds, preset.name, is_active, ds.accent)
                    .id(("fx-dev-preset", fx_id.0 as usize * 16 + idx))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.apply_fx_device_preset(track_id, fx_id, &preset_copy);
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            );
        }
        Some(bar)
    }

    pub(in crate::ui::views) fn render_collapsed_fx_strip_body(
        &self,
        track_id: TrackId,
        node: &FxNode,
        cx: &mut Context<Self>,
    ) -> Div {
        let ds = &self.ds;
        let fx_id = node.id;
        let active_preset = self.fx.active_device_preset.get(&fx_id).copied();

        let mut col = div()
            .flex_1()
            .w_full()
            .min_h_0()
            .p(px(6.0))
            .bg(rgb(ds.panel_dark))
            .flex()
            .flex_col()
            .items_center()
            .justify_between()
            .gap(px(6.0))
            .child(
                div()
                    .w_full()
                    .text_center()
                    .truncate()
                    .text_size(px(10.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(if node.enabled { ds.text } else { ds.muted }))
                    .child(node.name.clone()),
            );

        if let Some(preset_name) = active_preset {
            col = col.child(badge_tag(ds, preset_name, ds.accent));
        }

        if let Some(comp) = self.lua_components.instances.get(&fx_id)
            && let FxKind::Effect { parameters, .. } = &node.kind
            && let Some(primary_id) = primary_strip_control_id(&comp.descriptor().id)
            && let Some(ctrl) = comp
                .descriptor()
                .controls
                .iter()
                .find(|c| c.id == primary_id)
        {
            let val = parameters.get(&primary_id).copied().unwrap_or(ctrl.default);
            col = col.child(render_lua_control_knob(
                self,
                ds,
                track_id,
                fx_id,
                &comp.descriptor().id,
                ctrl,
                val,
                64.0,
                cx,
            ));
        } else {
            col = col.child(
                div()
                    .text_size(px(9.0))
                    .font_family("monospace")
                    .text_color(rgb(ds.muted))
                    .child(if node.enabled { "ACTIVE" } else { "BYPASS" }),
            );
        }

        col
    }
}
