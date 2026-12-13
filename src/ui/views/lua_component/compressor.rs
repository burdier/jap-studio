//! Dedicated Gain Reduction meter, interactive Transfer Curve, and status strip for Hay Comp.
use crate::ui::{
    DawApp, DesignSystem,
    components::curve_overlay::{
        CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
    },
};
use elevate::{
    musical::{
        fx::{FxEdit, FxId},
        track::TrackId,
    },
    primitives::compressor::Compressor,
};
use gpui::{Context, Div, IntoElement, div, prelude::*, px, relative, rgb};
use std::{collections::BTreeMap, rc::Rc};

/// Ableton-style Gain Reduction (GR) meter: amber bar descending from right to left.
pub(super) fn render_gr_meter(ds: &DesignSystem, gr_db: f32) -> Div {
    let gr_mag = gr_db.abs().clamp(0.0, 30.0);
    let frac = (gr_mag / 24.0).clamp(0.0, 1.0);
    let amber = 0xf59e0b_u32;
    let active = gr_mag > 0.1;
    let label = if active {
        format!("-{gr_mag:.1} dB")
    } else {
        "0.0 dB".to_owned()
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .text_xs()
                .child(div().text_color(rgb(ds.muted)).child("GR (Reduction)"))
                .child(
                    div()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(if active { amber } else { ds.muted }))
                        .child(label),
                ),
        )
        .child(
            div()
                .h(px(8.))
                .w_full()
                .rounded(px(3.))
                .bg(rgb(ds.panel))
                .border_1()
                .border_color(rgb(ds.frame_border()))
                .flex()
                .justify_end()
                .overflow_hidden()
                .child(div().h_full().w(relative(frac)).bg(rgb(amber))),
        )
}

/// Interactive transfer curve (Input vs Output dB) plus active Hay Comp pro telemetry pills.
pub(super) fn render_compressor_section(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    parameters: &BTreeMap<u32, f32>,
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

    let auto_db = if auto_gain {
        Compressor::auto_makeup_db(threshold, ratio, range)
    } else {
        0.0
    };
    let mut readout = format!("{threshold:.1} dB · {ratio:.1}:1 · Knee {knee:.1} dB");
    if range < 59.5 {
        readout.push_str(&format!(" · Max -{range:.0} dB"));
    }
    if auto_gain {
        readout.push_str(&format!(" · Auto +{auto_db:.1} dB"));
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
        x_labels: vec![
            "-60".into(),
            "-45".into(),
            "-30".into(),
            "-15".into(),
            "0 dB".into(),
        ],
        height_px: 96.0,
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
    if !badges.is_empty() {
        wrapper = wrapper.child(
            div()
                .flex()
                .flex_wrap()
                .gap_1()
                .children(badges.into_iter().map(|(text, color)| {
                    div()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(3.))
                        .bg(rgb(ds.panel))
                        .border_1()
                        .border_color(rgb(color))
                        .text_xs()
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(rgb(color))
                        .child(text)
                })),
        );
    }
    wrapper
}
