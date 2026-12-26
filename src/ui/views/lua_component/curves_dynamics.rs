//! Dynamics & harmonic curve visualizers and UI-Kit single-line meters (`Transient`, `Saturator`, `OTT`).
use crate::ui::{
    DawApp, DesignSystem,
    components::{
        curve_overlay::{
            CurveAnchor, CurveGesture, CurveModel, CurvePath, GestureHandler, interactive_curve_box,
        },
        device_layout::{DEVICE_CURVE_H, DEVICE_DUAL_CURVE_H, MeterBarMode, device_meter_bar},
        frequency,
    },
};
use elevate::musical::{
    fx::{FxEdit, FxId},
    track::TrackId,
};
use gpui::{Context, Div, IntoElement};
use std::rc::Rc;

/// Compact 14px bipolar dynamic shaping meter (+dB cyan right, -dB amber left).
pub(super) fn render_bipolar_db_meter(
    ds: &DesignSystem,
    title: &'static str,
    delta_db: f32,
) -> Div {
    let clamped = if delta_db.is_finite() {
        delta_db.clamp(-18.0, 18.0)
    } else {
        0.0
    };
    let active = clamped.abs() > 0.15;
    let color = if clamped >= 0.0 { ds.cyan } else { 0xf59e0b };
    let label = if active {
        format!("{clamped:+.1} dB")
    } else {
        "0.0 dB".to_owned()
    };
    device_meter_bar(
        ds,
        title,
        label,
        (clamped / 18.0).clamp(-1.0, 1.0),
        MeterBarMode::Bipolar,
        active,
        color,
    )
}

/// Compact 14px harmonic activity / saturation meter in dB for Hay Saturator.
pub(super) fn render_drive_meter(ds: &DesignSystem, sat_db: f32) -> Div {
    let mag = sat_db.abs().clamp(0.0, 24.0);
    let frac = (mag / 18.0).clamp(0.0, 1.0);
    let hot = 0xf97316_u32;
    let active = mag > 0.1;
    let label = if active {
        format!("{mag:.1} dB")
    } else {
        "Clean".to_owned()
    };
    device_meter_bar(
        ds,
        "Sat",
        label,
        frac,
        MeterBarMode::LeftToRight,
        active,
        hot,
    )
}

/// Interactive transient envelope plot: drag left (Attack) or right (Sustain).
pub(super) fn render_transient_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    attack_pct: f32,
    sustain_pct: f32,
    speed_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let atk = (attack_pct / 100.0).clamp(-1.0, 1.0);
    let sus = (sustain_pct / 100.0).clamp(-1.0, 1.0);
    let spd = (speed_pct / 100.0).clamp(0.0, 1.0);
    let atk_width = 0.08 + 0.14 * spd;

    let mut dry_pts = Vec::with_capacity(65);
    let mut wet_pts = Vec::with_capacity(65);
    for i in 0..=64 {
        let t = i as f32 / 64.0;
        let dry = if t < 0.04 {
            t / 0.04 * 0.56
        } else {
            let d = (t - 0.04) / 0.96;
            0.56 * (-d * 3.1).exp()
        };
        let atk_weight = if t < 0.02 {
            0.0
        } else {
            let u = ((t - 0.06) / atk_width).abs();
            (-u * u * 1.4).exp()
        };
        let sus_weight = ((t - (0.12 + atk_width * 0.7)) / 0.18).clamp(0.0, 1.0)
            * (1.0 - ((t - 0.85) / 0.15).clamp(0.0, 1.0) * 0.35);
        let gain = 2.0_f32.powf((atk * atk_weight + sus * sus_weight) * 0.85);
        let shaped = (dry * gain).clamp(0.02, 0.96);
        dry_pts.push((t, dry.clamp(0.02, 0.96)));
        wet_pts.push((t, shaped));
    }

    let atk_anchor_y = (0.50 + atk * 0.42).clamp(0.08, 0.94);
    let sus_anchor_y = (0.36 + sus * 0.36).clamp(0.08, 0.88);
    let readout = format!("Atk {attack_pct:+.0}% · Sus {sustain_pct:+.0}% · Spd {speed_pct:.0}%");

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: dry_pts,
                color: ds.muted,
                stroke_px: 1.2,
                fill_alpha: 0,
            },
            CurvePath {
                points: wet_pts,
                color: ds.cyan,
                stroke_px: 2.2,
                fill_alpha: 34,
            },
        ],
        anchors: vec![
            CurveAnchor {
                x: 0.12 + 0.08 * spd,
                y: atk_anchor_y,
                stem: true,
                crosshair: false,
                color: ds.accent,
            },
            CurveAnchor {
                x: 0.62,
                y: sus_anchor_y,
                stem: true,
                crosshair: false,
                color: ds.cyan,
            },
        ],
        header: "Left: Attack · Right: Sustain · Wheel: Speed · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            "Atk".into(),
            "Body".into(),
            "Sus".into(),
            "Tail".into(),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let bipolar = ((y.clamp(0.0, 1.0) - 0.5) * 200.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    if x < 0.44 {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, bipolar));
                    } else {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, bipolar));
                    }
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_speed = (speed_pct + delta.signum() * step).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_speed));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 50.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("transient-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Live transfer curve for Hay Saturator (Soft Sine, Tape, Hard Clip, Wavefold, Bitcrush).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_saturator_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    drive_db: f32,
    bias_pct: f32,
    tone_pct: f32,
    mode: u8,
    oversample: bool,
    v2: bool,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let mode_name = match mode {
        1 => "Tape",
        2 => "Hard",
        3 => "Fold",
        4 => "Crush",
        _ => "Sine",
    };
    let color = match mode {
        1 => 0xf59e0b,
        2 => ds.danger,
        3 => 0xa78bfa,
        4 => ds.cyan,
        _ => 0xf97316,
    };
    let curve_pts: Vec<(f32, f32)> = (0..=80)
        .map(|i| {
            let nx = i as f32 / 80.0;
            let x = nx * 2.0 - 1.0;
            let transfer = if v2 {
                elevate::primitives::saturator::transfer_v2
            } else {
                elevate::primitives::saturator::transfer_curve
            };
            let y = transfer(x, drive_db, bias_pct, mode);
            (nx, (y * 0.5 + 0.5).clamp(0.02, 0.98))
        })
        .collect();
    let drive_norm = (drive_db / 36.0).clamp(0.0, 1.0);
    let tone_norm = ((tone_pct + 100.0) / 200.0).clamp(0.0, 1.0);
    let os_tag = if oversample && mode != 4 { "2x" } else { "1x" };
    let readout = format!("{mode_name} · +{drive_db:.1}dB · Tone {tone_pct:+.0}% · {os_tag}");

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: vec![(0.0, 0.0), (1.0, 1.0)],
                color: ds.muted,
                stroke_px: 1.0,
                fill_alpha: 0,
            },
            CurvePath {
                points: curve_pts,
                color,
                stroke_px: 2.2,
                fill_alpha: 26,
            },
        ],
        anchors: vec![CurveAnchor {
            x: drive_norm,
            y: tone_norm,
            stem: false,
            crosshair: true,
            color,
        }],
        header: "Drag X: Drive · Y: Tone · Wheel: Bias · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: vec![
            "-1".into(),
            "-0.5".into(),
            "0".into(),
            "+0.5".into(),
            "+1".into(),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let next_drive = (x.clamp(0.0, 1.0) * 36.0 * 2.0).round() * 0.5;
                    let next_tone = ((y.clamp(0.0, 1.0) - 0.5) * 200.0)
                        .round()
                        .clamp(-100.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_drive));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_tone));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 2.0 } else { 8.0 };
                    let next_bias = (bias_pct + delta.signum() * step).clamp(-100.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_bias));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 6.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("saturator-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Interactive 3-band LR4 visualizer for Hay OTT (Low <120Hz · Mid · High >2.5kHz).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_ott_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    depth_pct: f32,
    low_db: f32,
    mid_db: f32,
    high_db: f32,
    changes: [f32; 3],
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let hz_to_x = frequency::x;
    let db_to_y = frequency::gain_y;
    let x_lo = hz_to_x(120.0);
    let x_hi = hz_to_x(2_500.0);
    let depth = (depth_pct / 100.0).clamp(0.0, 1.0);
    let [l, m, h] = changes;

    let mut main_pts = Vec::with_capacity(65);
    let mut up_pts = Vec::with_capacity(65);
    for i in 0..=64 {
        let nx = i as f32 / 64.0;
        let w_lo = 1.0 / (1.0 + ((nx - x_lo) / 0.045).exp());
        let w_hi = 1.0 / (1.0 + ((x_hi - nx) / 0.045).exp());
        let w_mid = (1.0 - w_lo - w_hi).clamp(0.0, 1.0);
        let gain_db = (low_db * w_lo + mid_db * w_mid + high_db * w_hi) * depth;
        let ott_lift = w_hi * h + w_mid * m + w_lo * l;
        main_pts.push((nx, db_to_y(gain_db)));
        up_pts.push((nx, db_to_y(gain_db + ott_lift)));
    }

    let readout = format!("Δ dB · L {l:+.1}  M {m:+.1}  H {h:+.1}");

    let model = CurveModel {
        grid_x: frequency::grid_x().into(),
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![
            CurvePath {
                points: up_pts,
                color: ds.cyan,
                stroke_px: 1.5,
                fill_alpha: 20,
            },
            CurvePath {
                points: main_pts,
                color: ds.focus_ink(),
                stroke_px: 2.3,
                fill_alpha: 30,
            },
        ],
        anchors: vec![
            CurveAnchor {
                x: x_lo * 0.5,
                y: db_to_y(low_db),
                stem: true,
                crosshair: false,
                color: ds.warning,
            },
            CurveAnchor {
                x: 0.5 * (x_lo + x_hi),
                y: db_to_y(mid_db),
                stem: true,
                crosshair: false,
                color: ds.focus_ink(),
            },
            CurveAnchor {
                x: 0.5 * (x_hi + 1.0),
                y: db_to_y(high_db),
                stem: true,
                crosshair: false,
                color: ds.cyan,
            },
        ],
        header: "Drag L / M / H dB · Wheel: Depth · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: frequency::labels(),
        height_px: DEVICE_DUAL_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let db = (frequency::gain_db(y) * 2.0).round() * 0.5;
                    let db = db.clamp(-12.0, 12.0);
                    let param = if x < x_lo {
                        4
                    } else if x < x_hi {
                        5
                    } else {
                        6
                    };
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, param, db));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_depth = (depth_pct + delta.signum() * step).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_depth));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 50.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 4, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 6, 0.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("ott-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}
