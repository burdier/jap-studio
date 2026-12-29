//! The three patch lanes are inputs. Knobs belong to the circuit on the right.
use super::*;
use crate::ui::components::{
    device_layout::{DEVICE_CURVE_H, DEVICE_GAP, MeterBarMode, device_meter_bar},
    patch_strip::{PatchCallback, patch_strip},
};
use crate::ui::components::{slider::slider_bar, tree::TreeStyle};
use elevate::primitives::lab_drive::{self, ORDERS};
use std::collections::BTreeMap;

// A user-edited Lua descriptor with different controls still gets the generic panel.
pub(super) fn supports(controls: &[AudioControl]) -> bool {
    let params = lab_drive::LabDrive::INFO.parameters;
    controls.len() == params.len()
        && controls.iter().zip(params).all(|(c, p)| {
            let options = match c.id {
                24..=27 | 29 => 2,
                5 => 4,
                6 => 3,
                7 => 6,
                8 | 13 | 18 => 5,
                _ => 0,
            };
            c.id == p.id.0
                && c.key == p.key
                && c.min == p.min
                && c.max == p.max
                && c.choices.len() == options
        })
}

fn patch_edit(app: &mut DawApp, track: TrackId, id: FxId, param: u32, value: f32) {
    if let Err(e) = app.edit_fx(track, FxEdit::Parameter(id, param, value)) {
        app.status_message = e;
    }
}

pub(super) fn panel(
    app: &DawApp,
    track: TrackId,
    id: FxId,
    parameters: &BTreeMap<u32, f32>,
    cx: &mut Context<DawApp>,
) -> Div {
    let ds = &app.ds;
    let effect = &app.lua_components.instances[&id];
    let desc = effect.descriptor();
    let controls = &desc.controls;
    let v: [f32; 31] = std::array::from_fn(|i| {
        parameters
            .get(&(i as u32))
            .copied()
            .unwrap_or(controls[i].default)
    });
    let mode = (v[6] as usize).min(2);
    let solo = v[5] as usize;
    let order = ORDERS[(v[7] as usize).min(5)];
    let colors = [ds.orange, ds.cyan, ds.pink];
    let names = [
        ["Low", "Mid", "High"],
        ["1st", "2nd", "3rd"],
        ["I", "II", "III"],
    ][mode];
    let cv = effect.monitor_value().clamp(0., 1.);
    let knob = |i: usize, cx: &mut Context<DawApp>| {
        knobs::render_lua_control_knob(
            app,
            ds,
            track,
            id,
            &desc.id,
            &controls[i],
            v[i],
            DEVICE_KNOB_W,
            cx,
        )
    };
    let step = |i: usize, prefix, cx: &mut Context<DawApp>| {
        render_lua_component_choices_inline(ds, track, id, &controls[i], v[i], prefix, cx)
    };
    let toggle =
        |param: usize, label: &'static str, tip: &'static str, color, cx: &mut Context<DawApp>| {
            let active = v[param] > 0.;
            let highlight = if matches!(param, 24 | 29) {
                active
            } else {
                !active
            };
            choice_button(ds, label, highlight, color)
                .id(("drive-switch", id.0 as usize * 32 + param))
                .tooltip(move |w, c| Tooltip::new(tip).build(w, c))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if param == 24 && (this.transport_active() || this.is_any_recording()) {
                            this.status_message =
                                "Stop playback to switch Lab Drive quality".into();
                        } else {
                            patch_edit(this, track, id, param as u32, if active { 0. } else { 1. });
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        };
    let mut left = div()
        .w(px(DEVICE_WIDE_VISUAL_W))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(DEVICE_GAP))
        .child(
            device_mode_row(ds)
                .justify_center()
                .child(step(6, false, cx))
                .child(toggle(24, if v[24] > 0. { "4×" } else { "Live" }, "4× reduces aliasing · Live saves CPU and has zero lookahead · Switch while stopped", ds.cyan, cx)),
        )
        .child(display(ds, track, id, v, colors, effect.sample_rate(), cx))
        .child(
            device_knob_grid()
                .gap(px(2.))
                .justify_center()
                .children([23, 4, 2, 3].map(|i| knob(i, cx))),
        );
    left = left.child(device_meter_bar(
        ds,
        "Drive CV",
        format!("{:.0}%", cv * 100.),
        cv,
        MeterBarMode::LeftToRight,
        cv > 0.001,
        ds.cyan,
    ));
    let set: PatchCallback = Rc::new(cx.listener(move |this, next: &[usize; 3], _, cx| {
        if let Some(index) = ORDERS.iter().position(|o| o == next) {
            patch_edit(this, track, id, 7, index as f32);
            cx.notify();
        }
    }));
    let pitch = 62.;
    let mut sources = div().flex().flex_col().flex_shrink_0();
    let mut cards = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(DEVICE_GAP));
    for i in 0..3 {
        let is_solo = solo == i + 1;
        let label = names[i];
        sources = sources.child(
            div().h(px(pitch)).flex().items_center().child(
                choice_button(ds, label, is_solo, colors[order[i]])
                    .id(("lab-listen", id.0 as usize * 3 + i))
                    .w(px(40.))
                    .justify_center()
                    .text_color(rgb(if is_solo { ds.text } else { colors[order[i]] }))
                    .tooltip(move |window, cx| {
                        Tooltip::new(format!("Solo {label} · Click again to hear all"))
                            .build(window, cx)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            patch_edit(
                                this,
                                track,
                                id,
                                5,
                                if is_solo { 0. } else { (i + 1) as f32 },
                            );
                            cx.stop_propagation();
                            cx.notify();
                        }),
                    ),
            ),
        );
        let base = 8 + 5 * i;
        let kind = (v[base] as usize).min(4);
        let off = v[25 + i] > 0.;
        let note = if off {
            "Bypass"
        } else {
            ["Soft", "BJT", "Valve", "Pair", "Clean"][kind]
        };
        let title = div()
            .w(px(90.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(3.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(toggle(
                        25 + i,
                        ["A", "B", "C"][i],
                        "Click to bypass this circuit and its level · Your settings stay in place",
                        colors[i],
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(px(9.5))
                            .text_color(rgb(if off { ds.orange } else { ds.muted }))
                            .child(note),
                    ),
            )
            .child(step(base, false, cx));
        cards = cards.child(
            device_mode_row(ds)
                .flex_nowrap()
                .gap(px(2.))
                .py_0()
                .h(px(pitch - DEVICE_GAP))
                .flex_shrink_0()
                .child(title)
                .children((base + 1..base + 5).map(|j| {
                    div()
                        .opacity(if off || (kind == 4 && j != base + 3) {
                            0.48
                        } else {
                            1.
                        })
                        .child(knob(j, cx))
                })),
        );
    }
    let patch = div()
        .flex()
        .items_center()
        .gap(px(2.))
        .child(sources)
        .child(patch_strip(
            ds,
            ("lab-patch", id.0 as usize).into(),
            order,
            order.map(|card| colors[card]),
            76.,
            pitch,
            set,
        ))
        .child(cards);
    let macro_bar =
        |param: usize, label: &'static str, tip: &'static str, color, cx: &mut Context<DawApp>| {
            let default = controls[param].default;
            let restore = Rc::new(cx.listener(move |this, _: &(), _, cx| {
                patch_edit(this, track, id, param as u32, default);
                cx.notify();
            }));
            let amount = Rc::new(cx.listener(move |this, value: &f32, _, cx| {
                patch_edit(this, track, id, param as u32, (value * 100.).round());
                cx.notify();
            }));
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(px(4.))
                .child(
                    div()
                        .id(("drive-tip", id.0 as usize * 32 + param))
                        .tooltip(move |w, c| Tooltip::new(tip).build(w, c))
                        .child(label),
                )
                .child(div().flex_1().min_w_0().child(slider_bar(
                    TreeStyle::from(ds),
                    color,
                    ("drive-macro", id.0 as usize * 32 + param).into(),
                    v[param] * 0.01,
                    amount,
                    restore,
                )))
                .child(
                    div()
                        .w(px(29.))
                        .text_right()
                        .child(format!("{:.0}%", v[param])),
                )
        };
    let hint = div()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(10.))
        .text_color(rgb(ds.muted))
        .child(step(7, true, cx))
        .child(macro_bar(
            28,
            "Punch",
            "Keep more of the original attack · Double-click to reset",
            ds.cyan,
            cx,
        ))
        .when(v[29] > 0., |el| {
            el.child(macro_bar(
                30,
                "Body",
                "Add bass harmonics and soften the upper edge · Double-click to reset",
                ds.orange,
                cx,
            ))
        })
        .when(v[29] == 0., |el| {
            el.child(div().flex_1().text_center().child("Body needs Warm"))
        })
        .child(
            toggle(
                29,
                if v[29] > 0. { "Warm" } else { "Classic" },
                "Switch between a warm split-band drive and the original circuit sound",
                ds.orange,
                cx,
            )
            .w(px(52.))
            .justify_center(),
        );
    device_split_body(ds).child(left).child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(patch)
            .child(hint),
    )
}

fn display(
    ds: &DesignSystem,
    track: TrackId,
    id: FxId,
    v: [f32; 31],
    colors: [u32; 3],
    sr: u32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement + use<> {
    let bands = v[6] == 0.;
    let sr = if v[24] > 0. { sr.saturating_mul(4) } else { sr };
    let order = ORDERS[(v[7] as usize).min(5)];
    let mut model = CurveModel {
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };
    if bands {
        model.header = "Drag the two crossover points · Double-click resets both".into();
        model.readout = format!(
            "{}  /  {}",
            knobs::format_fx_value("Hz", v[0]),
            knobs::format_fx_value("Hz", v[1])
        )
        .into();
        model.grid_x = frequency::grid_x().into();
        model.grid_y = vec![0.25, 0.5, 0.75];
        for j in 0..2 {
            model.anchors.push(CurveAnchor {
                x: frequency::x(v[j]),
                y: 0.69,
                stem: true,
                crosshair: false,
                color: ds.focus_ink(),
            });
        }
        let warp = |f: f32| (std::f32::consts::PI * (f / sr.max(8000) as f32).min(0.45)).tan();
        for i in 0..3 {
            let points = (0..=96)
                .map(|k| {
                    let x = k as f32 / 96.;
                    let w = warp(frequency::hz(x));
                    let lo = warp(v[0]);
                    let hi = warp(v[1]);
                    let rest = w / w.hypot(lo);
                    let gain = [
                        lo / w.hypot(lo),
                        rest * hi / w.hypot(hi),
                        rest * w / w.hypot(hi),
                    ][i];
                    (x, gain * 0.92 + 0.03)
                })
                .collect();
            model.curves.push(CurvePath {
                points,
                color: colors[order[i]],
                stroke_px: 1.7,
                fill_alpha: 25,
            });
        }
    } else {
        let transfer = if v[29] > 0. {
            lab_drive::warm_curve
        } else {
            lab_drive::curve
        };
        model.header = if v[29] > 0. {
            "Midrange transfer at rest · Drag to set drive"
        } else {
            "Static transfer · Drag to set drive"
        }
        .into();
        model.readout = if v[6] == 1. {
            "Series · transfer"
        } else {
            "Parallel · transfer"
        }
        .into();
        model.grid_x = vec![0.5];
        model.grid_y = vec![0.5];
        for (i, color) in colors.into_iter().enumerate() {
            let base = 8 + i * 5;
            let points = (0..=64)
                .map(|k| {
                    let x = k as f32 / 64.;
                    (
                        x,
                        0.5 + 0.46
                            * transfer(
                                if v[25 + i] > 0. { 4 } else { v[base] as usize },
                                v[base + 1],
                                v[base + 2],
                                x * 2. - 1.,
                            ),
                    )
                })
                .collect();
            model.curves.push(CurvePath {
                points,
                color,
                stroke_px: 1.6,
                fill_alpha: 0,
            });
            model.anchors.push(CurveAnchor {
                x: 0.18 + 0.32 * i as f32,
                y: v[base + 1] * 0.01,
                stem: true,
                crosshair: false,
                color,
            });
        }
    }
    let action: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, anchor, .. } if bands => {
                    let i = anchor.unwrap_or(0).min(1);
                    let spec = &lab_drive::LabDrive::INFO.parameters[i];
                    patch_edit(
                        this,
                        track,
                        id,
                        i as u32,
                        frequency::hz(x).round().clamp(spec.min, spec.max),
                    );
                }
                CurveGesture::Move {
                    y, anchor: Some(i), ..
                } => {
                    patch_edit(this, track, id, 9 + i as u32 * 5, y * 100.);
                }
                CurveGesture::Reset => {
                    let ids: &[usize] = if bands { &[0, 1] } else { &[9, 14, 19] };
                    for &i in ids {
                        patch_edit(
                            this,
                            track,
                            id,
                            i as u32,
                            lab_drive::LabDrive::INFO.parameters[i].default,
                        );
                    }
                }
                _ => return,
            }
            cx.notify();
        }));
    interactive_curve_box(("lab-drive-curve", id.0 as usize).into(), ds, model, action)
}
