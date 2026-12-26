//! Header preset stepper (`‹ Preset ›`) and collapsed `84px` strip body for native Hay FX cards.
use super::knobs::render_lua_control_knob;
use crate::ui::{
    DawApp,
    components::{
        button::badge_tag,
        device_layout::{ChoiceStepperConfig, StepCallback, choice_stepper},
    },
    fx::device_presets::{presets_for_device, primary_strip_control_id},
};
use elevate::musical::{
    fx::{FxId, FxKind, FxNode},
    track::TrackId,
};
use gpui::{Context, Div, ElementId, FontWeight, div, prelude::*, px, rgb};
use std::rc::Rc;

impl DawApp {
    /// Compact Ableton-style `‹ Preset ›` stepper mounted directly inside `device_header`,
    /// saving a full `28 px` horizontal row on every native FX card.
    pub(in crate::ui::views) fn render_fx_header_preset_stepper(
        &self,
        track_id: TrackId,
        fx_id: FxId,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let comp = self.lua_components.instances.get(&fx_id)?;
        let desc_id = comp.descriptor().id.as_str();
        let mut presets = presets_for_device(desc_id);
        if desc_id == super::COMP_ID
            && let Some(node) = self.fx_chain(track_id).and_then(|chain| chain.find(fx_id))
            && let FxKind::Effect { parameters, .. } = &node.kind
            && !super::compressor::v4(parameters)
            && let Some((last, earlier)) = presets.split_last()
            && last.params.contains(&(7, 4.))
        {
            presets = earlier;
        }
        if presets.is_empty() {
            return None;
        }
        let ds = &self.ds;
        let active_name = self
            .fx
            .active_device_preset
            .get(&fx_id)
            .copied()
            .filter(|name| presets.iter().any(|p| p.name == *name));
        let active_idx = active_name.and_then(|name| presets.iter().position(|p| p.name == name));
        let count = presets.len();

        let prev_preset = presets[active_idx.map_or(count - 1, |i| (i + count - 1) % count)];
        let next_preset = presets[active_idx.map_or(0, |i| (i + 1) % count)];

        let on_prev: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
            this.apply_fx_device_preset(track_id, fx_id, &prev_preset);
            cx.stop_propagation();
            cx.notify();
        }));
        let on_next: StepCallback = Rc::new(cx.listener(move |this, _, _, cx| {
            this.apply_fx_device_preset(track_id, fx_id, &next_preset);
            cx.stop_propagation();
            cx.notify();
        }));
        let on_cycle = on_next.clone();

        Some(choice_stepper(
            ds,
            ChoiceStepperConfig {
                id: ElementId::from(("fx-hdr-preset", fx_id.0 as usize)),
                prefix: None,
                value: active_name.unwrap_or("Preset").into(),
                tooltip: Some("Left-click: next preset · Right-click: previous".into()),
                active: active_name.is_some(),
                accent: ds.accent,
                max_val_w: 72.0,
            },
            on_prev,
            on_cycle,
            on_next,
        ))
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
            .w_full()
            .p(px(5.0))
            .bg(rgb(ds.panel_dark))
            .flex()
            .flex_col()
            .items_center()
            .justify_start()
            .gap(px(5.0))
            .child(
                self.fx_drag_title(track_id, node)
                    .w_full()
                    .text_center()
                    .text_size(px(9.5))
                    .font_weight(FontWeight::SEMIBOLD),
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
                56.0,
                cx,
            ));
        } else {
            col = col.child(
                div()
                    .text_size(px(8.5))
                    .font_family("monospace")
                    .text_color(rgb(ds.muted))
                    .child(if node.enabled { "ACTIVE" } else { "BYPASS" }),
            );
        }

        col
    }
}
