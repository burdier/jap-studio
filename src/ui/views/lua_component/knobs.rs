//! Rotary knob builder, per-FX color semantics, LFO/Env modulation arcs, and Multiband layout helpers.
use super::render_lua_component_choices_inline;
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::choice_button,
        device_layout::{DEVICE_KNOB_D, DEVICE_KNOB_W, device_mode_row, device_stack_body},
        fx_knob::{FxKnobConfig, fx_knob},
        knob::ModKnobArc,
        slider::{FractionSet, Reset},
    },
};
use elevate::{
    musical::{
        fx::{FxEdit, FxId},
        midi_map::MidiBindTarget,
        track::TrackId,
        track_automation::AutomationParam,
    },
    scripting::audio_components::AudioControl,
};
use gpui::{Context, Div, ElementId, FontWeight, IntoElement, div, prelude::*, px, rgb};
use std::{collections::BTreeMap, rc::Rc};

const AMBER: u32 = 0xf59e0b;

pub(super) fn knob_accent(
    ds: &DesignSystem,
    parameter: u32,
    accent: elevate::scripting::audio_components::panel::Accent,
) -> u32 {
    use elevate::scripting::audio_components::panel::Accent;
    match accent {
        Accent::Auto => fx_control_color(ds, super::COMP_ID, parameter),
        Accent::Amber => AMBER,
        Accent::Cyan => ds.cyan,
        Accent::Accent => ds.accent,
    }
}

pub(super) fn format_fx_value(unit: &str, value: f32) -> String {
    match unit {
        "Hz" if value < 10.0 => format!("{value:.2}Hz"),
        "Hz" if value >= 10_000.0 => format!("{:.1}kHz", value / 1000.0),
        "Hz" if value >= 1000.0 => format!("{:.2}k", value / 1000.0),
        "Hz" => format!("{value:.0}Hz"),
        "dB" => format!("{value:+.1}dB"),
        "ms" if value < 1.0 => format!("{value:.2}ms"),
        "ms" if value < 10.0 => format!("{value:.1}ms"),
        "ms" => format!("{value:.0}ms"),
        ":1" => format!("{value:.1}:1"),
        "%" => format!("{value:.0}%"),
        "s" => format!("{value:.2}s"),
        "st" => format!("{value:+.0}st"),
        "" => format!("{value:.2}"),
        other => format!("{value:.1}{other}"),
    }
}

pub(super) fn fx_control_color(ds: &DesignSystem, desc_id: &str, param_id: u32) -> u32 {
    match desc_id {
        "hay.fx.lab440_auto_filter" | "hay.fx.lab440_bjt" => match param_id {
            0 | 3 => ds.orange,
            2 | 5..=7 => ds.cyan,
            _ => ds.accent,
        },
        "hay.fx.lab_drive" => match param_id {
            8..=12 => ds.orange,
            13..=17 => ds.cyan,
            18..=22 => ds.pink,
            _ => ds.accent,
        },
        "hay.fx.lab440_drive" | "hay.fx.lab440_cap_osc" => ds.orange,
        "hay.fx.compressor" | "hay.fx.limiter" | "hay.fx.transient" => match param_id {
            5 | 6 => ds.cyan,
            _ => AMBER,
        },
        "hay.fx.saturator" => match param_id {
            3 | 4 => ds.cyan,
            _ => ds.orange,
        },
        "hay.fx.multiband_filter" => match param_id {
            4..=6 => ds.orange,
            8..=10 => ds.cyan,
            12..=14 => ds.pink,
            _ => ds.accent,
        },
        "hay.fx.grain_cloud" | "hay.fx.grain_harmony" | "hay.fx.grain_reverse" => match param_id {
            2 | 7 => ds.orange,
            0 | 1 => ds.accent,
            _ => ds.cyan,
        },
        "hay.fx.ott" => match param_id {
            4 => ds.orange,
            5 => ds.cyan,
            6 => ds.pink,
            _ => AMBER,
        },
        "hay.fx.echo" | "hay.fx.reverb" | "hay.fx.modulation" => ds.cyan,
        "hay.fx.shaper" | "hay.fx.disperser" | "hay.fx.erosion" => ds.accent,
        _ => ds.cyan,
    }
}

fn is_bipolar_control(control: &AudioControl) -> bool {
    control.min < 0.0 && control.max > 0.0
}

pub(super) fn collect_mod_arcs(
    app: &DawApp,
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    param_id: u32,
    base_norm: f32,
) -> Vec<ModKnobArc> {
    let target = AutomationParam::FxParam {
        fx: fx_id,
        param: param_id,
    };
    app.timeline
        .modulation
        .routes
        .iter()
        .filter(|r| r.track == track && r.param == target && r.enabled && r.depth.abs() > 1e-6)
        .take(4)
        .map(|r| {
            let color = if app.timeline.modulation.env_follower(r.source).is_some() {
                AMBER
            } else {
                ds.cyan
            };
            ModKnobArc {
                start_fraction: base_norm,
                end_fraction: (base_norm + r.depth).clamp(0.0, 1.0),
                color,
            }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(in crate::ui::views) fn render_lua_control_knob(
    app: &DawApp,
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    desc_id: &str,
    control: &AudioControl,
    value: f32,
    width: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement + use<> {
    let parameter = control.id;
    let default = control.default;
    let spec = control.clone();
    let frac = control.fraction(value);
    let mods = collect_mod_arcs(app, ds, track, fx_id, parameter, frac);
    let skin = (desc_id == super::COMP_ID)
        .then(|| {
            app.lua_components
                .panels
                .for_fx(fx_id)
                .knobs
                .iter()
                .find(|k| k.key == control.key)
        })
        .flatten();
    let color = skin.map_or_else(
        || fx_control_color(ds, desc_id, parameter),
        |k| knob_accent(ds, parameter, k.accent),
    );
    let armed = app.lfo_map_armed();

    let set: FractionSet = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
        if this.lfo_map_armed() {
            this.complete_lfo_map(
                track,
                AutomationParam::FxParam {
                    fx: fx_id,
                    param: parameter,
                },
            );
            cx.notify();
            return;
        }
        if this.midi_mapper.learn_mode() {
            this.arm_midi_learn(MidiBindTarget::FxParam {
                track,
                fx: fx_id,
                param: parameter,
            });
            cx.notify();
            return;
        }
        if let Err(error) = this.edit_fx(
            track,
            FxEdit::Parameter(fx_id, parameter, spec.from_fraction(*fraction)),
        ) {
            this.status_message = error;
        }
        cx.notify();
    }));

    let reset: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
        if let Err(error) = this.edit_fx(track, FxEdit::Parameter(fx_id, parameter, default)) {
            this.status_message = error;
        }
        cx.notify();
    }));

    let (label, value_text) = if desc_id == "hay.fx.compressor" && control.key == "range" {
        (control.label.as_str(), format!("{value:.1}dB"))
    } else if desc_id.starts_with("hay.fx.lab440_") {
        let name = match control.key.as_str() {
            "attack" => "Atk",
            "release" => "Rel",
            "mix" => "Mix",
            "sense" => "Sense",
            "threshold" => "Thresh",
            "resonance" => "Res",
            "freq" => "Freq",
            _ => control.label.as_str(),
        };
        let value_text = match control.unit.as_str() {
            "dB" if value.fract() == 0. => format!("{value:+.0}dB"),
            "oct" => format!("{value:+.2}"),
            _ => format_fx_value(&control.unit, value),
        };
        (name, value_text)
    } else if desc_id == "hay.fx.lab_drive" && (8..=22).contains(&parameter) {
        (
            control
                .label
                .split_once(' ')
                .map_or(control.label.as_str(), |(_, s)| s),
            format_fx_value(&control.unit, value),
        )
    } else if desc_id == "hay.fx.multiband_filter" && (4..=14).contains(&parameter) && width <= 44.
    {
        // Band identity is already in the column header.
        match parameter % 4 {
            0 => (
                "Freq",
                if value >= 1000. {
                    format!("{:.1}k", value / 1000.)
                } else {
                    format!("{value:.0}")
                },
            ),
            1 => ("Q", format!("{value:.2}")),
            2 => ("dB", format!("{value:+.1}")),
            _ => (
                control.label.as_str(),
                format_fx_value(&control.unit, value),
            ),
        }
    } else {
        (
            control.label.as_str(),
            format_fx_value(&control.unit, value),
        )
    };
    fx_knob(
        ds,
        FxKnobConfig {
            id: ElementId::from(("lua-fx-knob", (fx_id.0 as usize) * 64 + parameter as usize)),
            label: skin
                .and_then(|k| k.label.as_deref())
                .unwrap_or(label)
                .to_owned()
                .into(),
            value_text,
            fraction: frac,
            bipolar: is_bipolar_control(control),
            color,
            width,
            diameter: if width <= 50.0 { DEVICE_KNOB_D } else { 27.0 },
            map_armed: armed,
            mods: &mods,
        },
        set,
        reset,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_multiband_console(
    app: &DawApp,
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    desc_id: &str,
    controls: &[AudioControl],
    parameters: &BTreeMap<u32, f32>,
    cx: &mut Context<DawApp>,
) -> Div {
    let find_ctrl = |id: u32| controls.iter().find(|c| c.id == id);
    let val_of = |c: &AudioControl| parameters.get(&c.id).copied().unwrap_or(c.default);

    let mut top = device_mode_row(ds).justify_between();
    if let Some(solo_c) = find_ctrl(2) {
        top = top.child(render_lua_component_choices_inline(
            ds,
            track,
            fx_id,
            solo_c,
            val_of(solo_c),
            true,
            cx,
        ));
    }
    let mut globals = div().flex().items_center().gap(px(2.0));
    for id in [0u32, 1, 15] {
        if let Some(c) = find_ctrl(id) {
            globals = globals.child(render_lua_control_knob(
                app,
                ds,
                track,
                fx_id,
                desc_id,
                c,
                val_of(c),
                DEVICE_KNOB_W,
                cx,
            ));
        }
    }

    let bands: [(&str, u32, u32, [u32; 3]); 3] = [
        ("LOW", ds.orange, 3, [4, 5, 6]),
        ("MID", ds.cyan, 7, [8, 9, 10]),
        ("HIGH", ds.pink, 11, [12, 13, 14]),
    ];
    let solo_val = find_ctrl(2).map(val_of).unwrap_or(0.0).round() as usize;

    let mut band_cols = div().flex().w_full().gap(px(4.0)).items_start();
    for (b_idx, (band_title, band_col, mode_id, knob_ids)) in bands.into_iter().enumerate() {
        let dimmed = (1..=3).contains(&solo_val) && solo_val != b_idx + 1;
        let mut col = div()
            .flex_1()
            .min_w(px(132.0))
            .p(px(4.0))
            .rounded(px(ds.radius_sm))
            .bg(rgb(ds.panel))
            .border_1()
            .border_color(rgb(if dimmed { ds.frame_border() } else { band_col }))
            .when(dimmed, |d| d.opacity(0.45))
            .flex()
            .flex_col()
            .justify_start()
            .gap(px(3.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(9.0))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(band_col))
                            .child(band_title),
                    )
                    .when_some(find_ctrl(mode_id), |hdr, mc| {
                        hdr.child(flat_mode_cycle(
                            ds,
                            track,
                            fx_id,
                            mc,
                            val_of(mc),
                            band_col,
                            cx,
                        ))
                    }),
            );
        let mut knobs = div().flex().items_start().justify_between().gap(px(2.0));
        for kid in knob_ids {
            if let Some(c) = find_ctrl(kid) {
                knobs = knobs.child(render_lua_control_knob(
                    app,
                    ds,
                    track,
                    fx_id,
                    desc_id,
                    c,
                    val_of(c),
                    42.0,
                    cx,
                ));
            }
        }
        col = col.child(knobs);
        band_cols = band_cols.child(col);
    }

    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .justify_start()
        .gap(px(4.0))
        .child(top.child(globals))
        .child(band_cols)
}

pub(in crate::ui::views) fn render_generic_gain_controls(
    app: &DawApp,
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    gain: f32,
    cx: &mut Context<DawApp>,
) -> Div {
    let frac = (gain / 2.0).clamp(0.0, 1.0);
    let mods = collect_mod_arcs(app, ds, track, fx_id, 0, frac);
    let armed = app.lfo_map_armed();
    let set: FractionSet = Rc::new(cx.listener(move |this, fraction: &f32, _, cx| {
        if this.lfo_map_armed() {
            this.complete_lfo_map(
                track,
                AutomationParam::FxParam {
                    fx: fx_id,
                    param: 0,
                },
            );
            cx.notify();
            return;
        }
        let next = (*fraction * 2.0).clamp(0.0, 2.0);
        if let Err(e) = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next)) {
            this.status_message = e;
        }
        cx.notify();
    }));
    let reset: Reset = Rc::new(cx.listener(move |this, _, _, cx| {
        if let Err(e) = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 1.0)) {
            this.status_message = e;
        }
        cx.notify();
    }));

    device_stack_body(ds).items_center().child(fx_knob(
        ds,
        FxKnobConfig {
            id: ElementId::from(("utility-gain-knob", fx_id.0 as usize)),
            label: "Gain".into(),
            value_text: format!("{gain:.2}×"),
            fraction: frac,
            bipolar: false,
            color: ds.cyan,
            width: 58.0,
            diameter: 27.0,
            map_armed: armed,
            mods: &mods,
        },
        set,
        reset,
    ))
}

fn flat_mode_cycle(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    control: &AudioControl,
    value: f32,
    accent: u32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement + use<> {
    let idx = (value.round() as usize).min(control.choices.len().saturating_sub(1));
    let label = control.choices.get(idx).cloned().unwrap_or_default();
    let count = control.choices.len().max(1);
    let next = ((idx + 1) % count) as f32;
    let param = control.id;
    choice_button(ds, label, idx > 0, accent)
        .id(("mb-mode-cycle", (fx_id.0 as usize) * 32 + param as usize))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, param, next));
                cx.stop_propagation();
                cx.notify();
            }),
        )
}
