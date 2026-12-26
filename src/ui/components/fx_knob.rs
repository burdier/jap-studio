//! Compact rotary FX knob with vertical drag (Shift: fine), wheel, reset, map intercept, and modulation arcs.
use crate::ui::{
    DesignSystem,
    components::{
        knob::{self, KnobSpec, ModKnobArc, rotary_knob_with_mods},
        slider::{FractionSet, Reset},
    },
};
use gpui::{
    App, ElementId, IntoElement, MouseButton, ScrollEvent, SharedString, Window, div, prelude::*,
    px, rgb, rgba,
};
pub(in crate::ui) struct FxKnobConfig<'a> {
    pub id: ElementId,
    pub label: SharedString,
    pub value_text: String,
    pub fraction: f32,
    pub bipolar: bool,
    pub color: u32,
    pub width: f32,
    pub diameter: f32,
    pub map_armed: bool,
    pub mods: &'a [ModKnobArc],
}

pub(in crate::ui) fn fx_knob(
    ds: &DesignSystem,
    cfg: FxKnobConfig<'_>,
    on_set: FractionSet,
    on_reset: Reset,
) -> impl IntoElement + use<> {
    let clamped = cfg.fraction.clamp(0.0, 1.0);
    let accent = if cfg.map_armed { ds.warning } else { cfg.color };
    let knob_id = cfg.id.clone();
    let state_id = ElementId::from((cfg.id, "drag"));

    let on_wheel = on_set.clone();
    let reset_lbl = on_reset.clone();
    let map_armed = cfg.map_armed;

    let tip = format!("{} · {}", cfg.label, cfg.value_text);
    let caption = if cfg.width <= 60. {
        match cfg.label.as_str() {
            "Frequency" => "Freq".into(),
            "Resonance" => "Res".into(),
            "Low Xover" => "Lo Xover".into(),
            "High Xover" => "Hi Xover".into(),
            "Feedback" => "Feedbk".into(),
            "Diffusion" => "Diffus".into(),
            "Pre-Delay" | "Pre-delay" => "PreDly".into(),
            "Threshold" => "Thresh".into(),
            "Lookahead" if cfg.width <= 50. => "Ahead".into(),
            "Lookahead" => "Lookahd".into(),
            "Release" if cfg.width <= 50. => "Rel".into(),
            "Dry/Wet" if cfg.width <= 50. => "Mix".into(),
            "Stereo Link" => "Link".into(),
            "Downward" => "Down".into(),
            "Upward" => "Upward".into(),
            "HP Filter" => "HP".into(),
            "LP Filter" => "LP".into(),
            "Low Cut" => "Lo Cut".into(),
            "High Cut" => "Hi Cut".into(),
            _ => cfg.label,
        }
    } else {
        cfg.label
    };
    let label_el = knob::label(ds, caption)
        .when(map_armed, |l| l.text_color(rgb(ds.warning)))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            if !map_armed {
                reset_lbl(&(), window, cx);
                cx.stop_propagation();
            }
        });

    let dial = div()
        .relative()
        .w(px(cfg.diameter))
        .h(px(cfg.diameter))
        .flex()
        .items_center()
        .justify_center()
        .child(rotary_knob_with_mods(
            ds,
            KnobSpec {
                fraction: clamped,
                bipolar: cfg.bipolar,
                color: accent,
                diameter: cfg.diameter,
            },
            cfg.mods,
        ))
        .child(knob::drag_surface(
            state_id, clamped, map_armed, on_set, on_reset,
        ));
    let readout_el = knob::readout(ds, cfg.value_text, accent);
    knob::frame(ds, cfg.width)
        .id(knob_id)
        .tooltip(move |window, cx| {
            gpui::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
        .when(map_armed, |el| {
            el.bg(rgba((accent << 8) | 0x16))
                .border_color(rgba((accent << 8) | 0xaa))
                .cursor_pointer()
        })
        .on_scroll(
            move |event: &ScrollEvent, window: &mut Window, cx: &mut App| {
                let scroll = event.delta.pixel_delta(px(20.0));
                let delta = f32::from(scroll.y);
                if delta == 0.0 {
                    return;
                }
                let step = knob::wheel_step(event.modifiers.shift);
                let next = (clamped + delta.signum() * step).clamp(0.0, 1.0);
                on_wheel(&next, window, cx);
                cx.stop_propagation();
            },
        )
        .child(label_el)
        .child(dial)
        .child(readout_el)
}
