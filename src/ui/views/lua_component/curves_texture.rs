//! Rhythmic, phase & texture curve visualizers (`Hay Shaper`, `Hay Disperser`, `Hay Mod`, `Hay Erosion`).
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::DEVICE_CURVE_H,
        frequency,
    },
};
use elevate::musical::{
    fx::{FxEdit, FxId},
    track::TrackId,
};
use gpui::{Context, IntoElement};
use std::rc::Rc;

/// Interactive rhythmic envelope curve for Hay Shaper (Depth, Curve, Phase, and bass-only Split).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_shaper_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    shape: u8,
    rate: u8,
    depth_pct: f32,
    curve_pct: f32,
    phase_pct: f32,
    split_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::shaper::{evaluate_shape, rate_label};

    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let phase_off = phase_pct / 100.0;
    let pts: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let env = evaluate_shape(nx + phase_off, shape, curve_pct);
            let gain = (1.0 - depth * (1.0 - env)).clamp(0.0, 1.0);
            (nx, 0.06 + gain * 0.88)
        })
        .collect();

    let anchor_x = ((curve_pct + 100.0) / 200.0).clamp(0.06, 0.94);
    let anchor_y = (0.06 + (1.0 - depth) * 0.88).clamp(0.06, 0.94);
    let color = if split_hz > 22.0 { ds.cyan } else { ds.warning };
    let band_tag = if split_hz > 22.0 {
        format!("Sub < {split_hz:.0}Hz")
    } else {
        "Full".into()
    };
    let readout = format!(
        "{} · D {depth_pct:.0}% · Crv {curve_pct:+.0}% · {band_tag}",
        rate_label(rate)
    );

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.94),
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.3,
            fill_alpha: 38,
        }],
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: anchor_y,
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Drag X: Curve · Y: Depth · Wheel: Phase · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "0%".into(),
            "25%".into(),
            "50%".into(),
            "75%".into(),
            "100%".into(),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let next_curve = ((x.clamp(0.0, 1.0) * 200.0) - 100.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    let next_depth = ((1.0 - y.clamp(0.0, 1.0)) * 100.0)
                        .round()
                        .clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_depth));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_curve));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 1.0 } else { 4.0 };
                    let next_phase = (phase_pct + delta.signum() * step)
                        .round()
                        .clamp(-50.0, 50.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_phase));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 80.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("shaper-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Interactive all-pass group delay curve for Hay Disperser.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_disperser_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    freq_hz: f32,
    amount: f32,
    pinch_pct: f32,
    spread_pct: f32,
    mix_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::disperser::group_delay_profile;

    let hz_to_x = frequency::x;
    let anchor_x = hz_to_x(freq_hz);
    let anchor_y = (0.08 + (pinch_pct / 100.0).clamp(0.0, 1.0) * 0.84).clamp(0.08, 0.92);
    let spread = (spread_pct / 100.0).clamp(0.0, 1.0);

    let pts_l: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let nx = i as f32 / 72.0;
            let hz = frequency::hz(nx);
            let fc = (freq_hz * (1.0 - spread * 0.14)).max(20.0);
            let y = 0.06 + group_delay_profile(hz, fc, amount, pinch_pct) * 0.88;
            (nx, y)
        })
        .collect();
    let mut curves = vec![CurvePath {
        points: pts_l,
        color: ds.cyan,
        stroke_px: 2.2,
        fill_alpha: 34,
    }];
    if spread > 0.02 {
        let pts_r: Vec<(f32, f32)> = (0..=72)
            .map(|i| {
                let nx = i as f32 / 72.0;
                let hz = frequency::hz(nx);
                let fc = (freq_hz * (1.0 + spread * 0.14)).min(18_000.0);
                let y = 0.06 + group_delay_profile(hz, fc, amount, pinch_pct) * 0.88;
                (nx, y)
            })
            .collect();
        curves.push(CurvePath {
            points: pts_r,
            color: ds.accent,
            stroke_px: 1.6,
            fill_alpha: 0,
        });
    }

    // At a phase difference of pi the magnitude is |dry - wet|.
    let minimum = (1. - 0.02 * mix_pct).abs();
    let note = if minimum < 0.001 {
        "Full cancellation possible".to_owned()
    } else if minimum < 0.99 {
        format!("Notches to {:.1} dB", 20. * minimum.log10())
    } else if mix_pct > 0. {
        "Watch peaks".to_owned()
    } else {
        "Dry".to_owned()
    };
    let readout = format!("{freq_hz:.0} Hz · {amount:.0} stg · {note}");
    let model = CurveModel {
        grid_x: frequency::grid_x().into(),
        grid_y: vec![0.25, 0.5, 0.75],
        curves,
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: anchor_y,
            stem: true,
            crosshair: true,
            color: ds.cyan,
        }],
        header: "Drag X: Frequency · Y: Pinch · Wheel: Stages · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: frequency::labels(),
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let hz = frequency::hz(x).round().clamp(20.0, 12_000.0);
                    let next_pinch = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_pinch));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 1.0 } else { 2.0 };
                    let next_amt = (amount + delta.signum() * step).round().clamp(1.0, 32.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_amt));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 220.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 16.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 50.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("disperser-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Stereo L/R sweep visualizer for Hay Mod (Chorus / Flanger / Phaser).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_modulation_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    sync: bool,
    rate_hz: f32,
    rate_div: u8,
    depth_pct: f32,
    feedback_pct: f32,
    stereo_deg: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::modulation::{MODE_FLANGER, MODE_PHASER, division_label};

    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let cycles = if sync {
        (1.0 + f32::from(rate_div) * 0.45).clamp(1.0, 4.5)
    } else {
        (0.8 + rate_hz.ln().max(0.0) * 1.1).clamp(0.8, 4.5)
    };
    let phase_r = stereo_deg.to_radians();
    let pts_l: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let s = (nx * cycles * std::f32::consts::TAU).sin();
            (nx, (0.5 + s * 0.40 * depth).clamp(0.06, 0.94))
        })
        .collect();
    let pts_r: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let s = (nx * cycles * std::f32::consts::TAU + phase_r).sin();
            (nx, (0.5 + s * 0.40 * depth).clamp(0.06, 0.94))
        })
        .collect();

    let (mode_name, primary) = match mode {
        MODE_FLANGER => ("Flanger", ds.warning),
        MODE_PHASER => ("Phaser", ds.accent),
        _ => ("Chorus", ds.cyan),
    };
    let rate_tag = if sync {
        division_label(rate_div).to_string()
    } else {
        format!("{rate_hz:.2}Hz")
    };
    let readout = format!("{mode_name} · {rate_tag} · D {depth_pct:.0}% · FB {feedback_pct:+.0}%");
    let rate_x = if sync {
        (f32::from(rate_div) / 7.0).clamp(0.05, 0.95)
    } else {
        ((rate_hz / 0.05).ln() / (12.0_f32 / 0.05).ln()).clamp(0.05, 0.95)
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: pts_l,
                color: primary,
                stroke_px: 2.2,
                fill_alpha: 28,
            },
            CurvePath {
                points: pts_r,
                color: ds.success,
                stroke_px: 1.5,
                fill_alpha: 0,
            },
        ],
        anchors: vec![CurveAnchor {
            x: rate_x,
            y: (0.08 + depth * 0.84).clamp(0.08, 0.92),
            stem: true,
            crosshair: true,
            color: primary,
        }],
        header: "Drag X: Rate · Y: Depth · Wheel: Feedback · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "L / R".into(),
            "Phase".into(),
            format!("{stereo_deg:.0}°").into(),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let next_depth = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, next_depth));
                    if sync {
                        let div = (x.clamp(0.0, 1.0) * 7.0).round().clamp(0.0, 7.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, div));
                    } else {
                        let hz =
                            (0.05 * (12.0_f32 / 0.05).powf(x.clamp(0.0, 1.0))).clamp(0.05, 12.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, hz));
                    }
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_fb = (feedback_pct + delta.signum() * step)
                        .round()
                        .clamp(-90.0, 90.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_fb));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 0.8));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 55.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 25.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("modulation-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Interactive modulation band spectral curve for Hay Erosion.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_erosion_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    freq_hz: f32,
    width_q: f32,
    amount_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::erosion::{MODE_SINE, MODE_WIDE_NOISE};

    let hz_to_x = frequency::x;
    let anchor_x = hz_to_x(freq_hz);
    let amt = (amount_pct / 100.0).clamp(0.0, 1.0);
    let q_eff = if mode == MODE_SINE {
        14.0
    } else {
        width_q.clamp(0.2, 8.0)
    };

    let pts: Vec<(f32, f32)> = (0..=72)
        .map(|i| {
            let nx = i as f32 / 72.0;
            let hz = frequency::hz(nx);
            let ratio = hz / freq_hz.max(200.0);
            let diff = ratio - 1.0 / ratio;
            let mag = 1.0 / (1.0 + (q_eff * diff).powi(2)).sqrt();
            (nx, (0.06 + mag * amt * 0.88).clamp(0.06, 0.94))
        })
        .collect();

    let (mode_name, color) = match mode {
        MODE_SINE => ("Sine FM", ds.accent),
        MODE_WIDE_NOISE => ("Wide Noise", ds.cyan),
        _ => ("Noise", ds.warning),
    };
    let readout = format!("{mode_name} · {freq_hz:.0}Hz · Q {width_q:.1} · {amount_pct:.0}%");

    let model = CurveModel {
        grid_x: frequency::grid_x().into(),
        grid_y: vec![0.25, 0.5, 0.75],
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.2,
            fill_alpha: 36,
        }],
        anchors: vec![CurveAnchor {
            x: anchor_x,
            y: (0.06 + amt * 0.88).clamp(0.06, 0.94),
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Drag X: Frequency · Y: Amount · Wheel: Width Q · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: frequency::labels(),
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let hz = frequency::hz(x).round().clamp(200.0, 18_000.0);
                    let next_amt = (y.clamp(0.0, 1.0) * 100.0).round().clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_amt));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 0.1 } else { 0.35 };
                    let next_q = (width_q + delta.signum() * step).clamp(0.2, 8.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_q));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 3500.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 1.5));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 35.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("erosion-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}
