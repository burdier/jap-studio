//! Dedicated Gain Reduction meter, interactive Transfer Curve, and status strip for Hay Comp.
use super::compressor_history;
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        button::badge_tag,
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::{DEVICE_DUAL_CURVE_H, MeterBarMode, device_meter_bar},
    },
};
use elevate::{
    musical::{
        fx::{FxEdit, FxId},
        track::TrackId,
    },
    primitives::compressor::Compressor,
    scripting::audio_components::{AudioControl, SOUND},
};
use gpui::{Context, Div, IntoElement, div, prelude::*, px};
use std::{borrow::Cow, collections::BTreeMap, rc::Rc};

/// Ableton-style single-line Gain Reduction (GR) meter: amber bar descending from right to left.
pub(super) fn render_gr_meter(ds: &DesignSystem, gr_db: f32) -> Div {
    let gr_mag = gr_db.abs().clamp(0.0, 30.0);
    let frac = (gr_mag / 24.0).clamp(0.0, 1.0);
    let amber = 0xf59e0b_u32;
    let active = gr_mag > 0.1;
    let label = if active {
        format!("-{gr_mag:.1}dB")
    } else {
        "0.0dB".to_owned()
    };
    device_meter_bar(
        ds,
        "GR",
        label,
        frac,
        MeterBarMode::RightToLeft,
        active,
        amber,
    )
}

pub(in crate::ui::views) fn v4(parameters: &BTreeMap<u32, f32>) -> bool {
    parameters.get(&SOUND).copied().unwrap_or(0.) >= 3.
}

// Use the same style set in the rack and the open detector circuit.
pub(in crate::ui::views) fn choice<'a>(
    control: &'a AudioControl,
    parameters: &BTreeMap<u32, f32>,
) -> Cow<'a, AudioControl> {
    let mut display = Cow::Borrowed(control);
    if control.id == 7 && !v4(parameters) && control.choices.len() == 5 {
        display.to_mut().choices.truncate(4);
    } else if control.id == 17 && v4(parameters) && control.choices.len() == 2 {
        display.to_mut().choices[1] = "Auto LUFS".into();
    }
    display
}

pub(super) fn render_compressor_section(
    app: &DawApp,
    track: TrackId,
    fx_id: FxId,
    parameters: &BTreeMap<u32, f32>,
    cx: &mut Context<DawApp>,
) -> Div {
    let history = app.fx.comp_history.get(&fx_id);
    let live = history
        .and_then(|h| h.show_history)
        .unwrap_or_else(|| v4(parameters));
    let lufs = v4(parameters) && parameters.get(&17).is_some_and(|v| *v >= 0.5);
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .child(compressor_history::tabs(app, fx_id, live, lufs, cx))
        .child(if live {
            compressor_history::display(&app.ds, history)
        } else {
            render_comp_curve(&app.ds, track, fx_id, parameters, false, cx)
        })
}

pub(in crate::ui::views) fn render_comp_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    parameters: &BTreeMap<u32, f32>,
    compact: bool,
    cx: &mut Context<DawApp>,
) -> Div {
    let threshold = parameters.get(&0).copied().unwrap_or(-18.0);
    let ratio = parameters.get(&1).copied().unwrap_or(2.0);
    let knee = parameters.get(&4).copied().unwrap_or(6.0);
    let lookahead = parameters.get(&10).copied().unwrap_or(0.0);
    let hold = parameters.get(&11).copied().unwrap_or(0.0);
    let range = parameters.get(&12).copied().unwrap_or(60.0);
    let sc_listen = parameters.get(&15).copied().unwrap_or(0.0) >= 0.5;
    let link = parameters.get(&16).copied().unwrap_or(100.0);
    let auto_gain = parameters.get(&17).copied().unwrap_or(0.0) >= 0.5;
    let drive = parameters.get(&18).copied().unwrap_or(0.0);

    let db_to_norm = |db: f32| ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let transfer_out = |in_db: f32| -> f32 {
        let raw_out = Compressor::transfer_db(in_db, threshold, ratio, knee);
        let gr = (in_db - raw_out).clamp(0.0, range.max(0.0));
        (in_db - gr).clamp(-60.0, 0.0)
    };

    let curve_pts: Vec<(f32, f32)> = (0..=60)
        .map(|i| {
            let in_db = -60.0 + i as f32;
            (db_to_norm(in_db), db_to_norm(transfer_out(in_db)))
        })
        .collect();
    let thresh_norm = db_to_norm(threshold);

    let mut readout = format!("{threshold:.1}dB · {ratio:.1}:1 · K{knee:.0}");
    if range < 59.5 {
        readout.push_str(&format!(" · -{range:.0}"));
    }
    if auto_gain && !v4(parameters) {
        let auto_db = Compressor::auto_makeup_db(threshold, ratio, range);
        readout.push_str(&format!(" · +{auto_db:.1}"));
    } else if auto_gain && compact {
        readout.push_str(" · LUFS");
    }

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        curves: vec![
            CurvePath {
                points: vec![(0.0, 0.0), (1.0, 1.0)],
                color: ds.muted,
                stroke_px: 1.0,
                fill_alpha: 0,
            },
            CurvePath {
                points: curve_pts,
                color: 0xf59e0b,
                stroke_px: 2.0,
                fill_alpha: 24,
            },
        ],
        anchors: vec![CurveAnchor {
            x: thresh_norm,
            y: thresh_norm,
            stem: false,
            crosshair: true,
            color: ds.cyan,
        }],
        header: "TRANSFER".into(),
        readout: readout.into(),
        x_labels: if compact {
            Vec::new()
        } else {
            vec![
                "-60".into(),
                "-45".into(),
                "-30".into(),
                "-15".into(),
                "0dB".into(),
            ]
        },
        height_px: if compact { 34. } else { DEVICE_DUAL_CURVE_H },
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let next_thresh = (-60.0 + x.clamp(0.0, 1.0) * 60.0).clamp(-60.0, 0.0);
                    let pull = (x - y).clamp(0.0, 1.0);
                    let next_ratio = (1.0 + pull * 19.0).clamp(1.0, 20.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_thresh));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_ratio));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 0.5 } else { 1.5 };
                    let next_knee = (knee + delta.signum() * step).clamp(0.0, 18.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, next_knee));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, -18.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 2.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 6.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    let mut badges: Vec<(String, u32)> = Vec::new();
    if sc_listen {
        badges.push(("SC LISTEN ON".into(), ds.orange));
    }
    if lookahead > 0.05 {
        badges.push((format!("LA {lookahead:.1} ms"), ds.cyan));
    }
    if hold >= 1.0 {
        badges.push((format!("Hold {hold:.0} ms"), ds.cyan));
    }
    if link < 99.0 {
        badges.push((format!("Link {link:.0}%"), ds.accent));
    }
    if drive >= 1.0 {
        badges.push((format!("Drive {drive:.0}%"), 0xf59e0b));
    }

    let mut wrapper = div().flex().flex_col().gap_1().child(
        interactive_curve_box(
            gpui::ElementId::Name(format!("comp-curve-{}", fx_id.0).into()),
            ds,
            model,
            on_gesture,
        )
        .into_any_element(),
    );
    if !compact && !badges.is_empty() {
        wrapper = wrapper.child(
            div().flex().flex_wrap().gap(px(3.)).children(
                badges
                    .into_iter()
                    .map(|(text, color)| badge_tag(ds, text, color)),
            ),
        );
    }
    wrapper
}
