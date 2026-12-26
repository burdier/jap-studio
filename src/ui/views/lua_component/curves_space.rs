//! Spatial & stereo curve visualizers for native Lua FX (`Hay Echo`, `Hay Reverb`, `Hay Utility Pro`).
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

// In ping-pong mode only L receives the input. Every further
// arrival traverses the opposite line and one feedback stage.
fn echo_taps(ping_pong: bool, l: f32, r: f32, feedback: f32, span: f32) -> [Vec<(f32, f32)>; 2] {
    let mut paths = [vec![(0., 0.)], vec![(0., 0.)]];
    for (ch, path) in paths.iter_mut().enumerate() {
        for i in 0..8 {
            let (at, bounces) = if ping_pong {
                (
                    i as f32 * (l + r) + if ch == 0 { l } else { l + r },
                    2 * i + ch,
                )
            } else {
                ((i + 1) as f32 * if ch == 0 { l } else { r }, i)
            };
            let x = at / span;
            let amplitude = 0.92 * feedback.powi(bounces as i32);
            if x > 1. || amplitude < 0.001 {
                break;
            }
            let half_width = (x * 0.4).min(0.006);
            path.extend([
                (x - half_width, 0.),
                (x, amplitude),
                ((x + half_width).min(1.), 0.),
            ]);
        }
        path.push((1., 0.));
    }
    paths
}

fn echo_label(ms: f32) -> gpui::SharedString {
    if ms >= 1000. {
        format!("{:.2}s", ms / 1000.).into()
    } else {
        format!("{ms:.0}ms").into()
    }
}

/// Interactive visualizer of L/R echoes and feedback decay inspired by Ableton Echo.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_echo_visualizer(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    mode: u8,
    v3: bool,
    sync: bool,
    bpm: f64,
    time_l_ms: f32,
    time_r_ms: f32,
    div_l: u8,
    div_r: u8,
    feedback_pct: f32,
    lp_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let time = |index, ms| {
        if sync {
            let synced = elevate::primitives::echo::division_ms(index, bpm);
            if v3 { synced } else { synced.min(2000.) }
        } else {
            ms
        }
    };
    let eff_l = time(div_l, time_l_ms);
    let eff_r = time(div_r, time_r_ms);
    let fb = (feedback_pct / 100.0).clamp(0.0, 0.95);
    let span_ms = eff_l.max(eff_r) * 5.25;
    let [left_curve, right_curve] = echo_taps(mode == 1, eff_l, eff_r, fb, span_ms);

    let norm_x = if sync {
        (f32::from(div_l) / 8.0).clamp(0.0, 1.0)
    } else {
        ((eff_l / 1.0).ln() / 2000.0_f32.ln()).clamp(0.0, 1.0)
    };
    let norm_y = (feedback_pct / 95.0).clamp(0.0, 1.0);
    let mode_tag = match mode {
        1 => "Ping Pong",
        2 => "Mid/Side",
        _ => "Stereo",
    };
    let header = if sync {
        format!("ECHO · {mode_tag} · {bpm:.0}")
    } else {
        format!("ECHO · {mode_tag}")
    };
    let readout = if sync {
        format!(
            "L {} · R {} · FB {feedback_pct:.0}%",
            elevate::primitives::echo::division_label(div_l),
            elevate::primitives::echo::division_label(div_r),
        )
    } else {
        format!("L {eff_l:.0}ms · R {eff_r:.0}ms · {feedback_pct:.0}%")
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.33, 0.66],
        curves: vec![
            CurvePath {
                points: right_curve,
                color: 0xf59e0b,
                stroke_px: 1.6,
                fill_alpha: 20,
            },
            CurvePath {
                points: left_curve,
                color: ds.cyan,
                stroke_px: 2.0,
                fill_alpha: 28,
            },
        ],
        anchors: vec![CurveAnchor {
            x: norm_x,
            y: norm_y,
            stem: true,
            crosshair: false,
            color: ds.accent,
        }],
        header: header.into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            echo_label(span_ms * 0.25),
            echo_label(span_ms * 0.5),
            echo_label(span_ms * 0.75),
            echo_label(span_ms),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let ratio_rl = (time_r_ms / time_l_ms.max(1.0)).clamp(0.25, 4.0);
    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    if sync {
                        let next_div = (x.clamp(0.0, 1.0) * 8.0).round().clamp(0.0, 8.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, next_div));
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, next_div));
                    } else {
                        let next_l = 2000.0_f32.powf(x.clamp(0.0, 1.0)).clamp(1.0, 2000.0);
                        let next_r = (next_l * ratio_rl).clamp(1.0, 2000.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_l));
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_r));
                    }
                    let next_fb = (y.clamp(0.0, 1.0) * 95.0).clamp(0.0, 95.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_fb));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let mult = if delta > 0.0 {
                        if fine { 1.05 } else { 1.18 }
                    } else if fine {
                        1.0 / 1.05
                    } else {
                        1.0 / 1.18
                    };
                    let next_lp = (lp_hz * mult).clamp(500.0, 20000.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, next_lp));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 375.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 375.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, 3.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, 3.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 42.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 5, 6500.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("echo-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Interactive Pre-Delay + Decay / Freeze envelope visualizer inspired by Ableton Reverb.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_reverb_visualizer(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    freeze: bool,
    v3: bool,
    sync: bool,
    bpm: f64,
    predelay_ms: f32,
    decay_s: f32,
    pre_div: u8,
    decay_div: u8,
    size_pct: f32,
    mix_pct: f32,
    early_pct: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let eff_pre = if sync {
        elevate::primitives::reverb::predelay_sync_ms(pre_div, bpm)
    } else {
        predelay_ms
    };
    let eff_decay = if sync {
        elevate::primitives::reverb::decay_sync_s(decay_div, bpm)
    } else {
        decay_s
    };
    let eff_pre = if v3 { eff_pre } else { eff_pre.min(250.) };
    let eff_decay = if v3 {
        eff_decay
    } else {
        eff_decay.clamp(0.2, 20.)
    };
    let late_offset = 1499. / 48_000. * (0.35 + 0.0095 * size_pct);
    let pre_s = eff_pre * 0.001;
    let late_s = pre_s + late_offset;
    let span_s = late_s + (eff_decay * 1.25).max(0.25);
    let pre_x = pre_s / span_s;
    let late_x = late_s / span_s;
    let wet_h = (0.25 + (mix_pct / 100.0) * 0.7).clamp(0.2, 0.95);

    let mut env = vec![(0.0, 0.0), (pre_x, 0.)];
    if v3 && !freeze && early_pct > 0. {
        env.push((pre_x, wet_h * early_pct * 0.01));
    }
    env.push((late_x, 0.));
    for i in 0..=48 {
        let t_frac = i as f32 / 48.0;
        let x = late_x + t_frac * (1.0 - late_x);
        let t_sec = t_frac * (span_s - late_s);
        let y = if freeze {
            wet_h * 0.86
        } else {
            let lin = 10.0_f32.powf(-3.0 * t_sec / eff_decay.max(0.2));
            (wet_h * lin.powf(0.45)).clamp(0.0, 0.95)
        };
        env.push((x, y));
    }

    let decay_norm = if sync {
        (f32::from(decay_div) / 5.0).clamp(0.0, 1.0)
    } else {
        ((eff_decay / 0.2).ln() / (20.0_f32 / 0.2).ln()).clamp(0.0, 1.0)
    };
    let mix_norm = (mix_pct / 100.0).clamp(0.0, 1.0);
    let color = if freeze { 0x38bdf8 } else { ds.cyan };
    let header = if freeze {
        "REVERB · FREEZE ∞".to_owned()
    } else if sync {
        format!("REVERB · SYNC {bpm:.0}")
    } else {
        "REVERB · SPACE".to_owned()
    };
    let readout = if sync {
        format!(
            "Pre {} · {} ({eff_decay:.1}s)",
            elevate::primitives::reverb::predelay_div_label(pre_div),
            elevate::primitives::reverb::decay_div_label(decay_div),
        )
    } else {
        format!("Pre {eff_pre:.0}ms · {eff_decay:.1}s · {mix_pct:.0}%")
    };

    let model = CurveModel {
        grid_x: vec![0.25, 0.5, 0.75],
        grid_y: vec![0.33, 0.66],
        curves: vec![CurvePath {
            points: env,
            color,
            stroke_px: 2.0,
            fill_alpha: if freeze { 44 } else { 30 },
        }],
        anchors: vec![CurveAnchor {
            x: decay_norm,
            y: mix_norm,
            stem: false,
            crosshair: true,
            color: if freeze { 0x38bdf8 } else { ds.accent },
        }],
        header: header.into(),
        readout: readout.into(),
        x_labels: vec![
            "0".into(),
            format!("{:.1}s", span_s * 0.25).into(),
            format!("{:.1}s", span_s * 0.5).into(),
            format!("{:.1}s", span_s * 0.75).into(),
            format!("{:.1}s", span_s).into(),
        ],
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    if sync {
                        let next_div = (x.clamp(0.0, 1.0) * 5.0).round().clamp(0.0, 5.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, next_div));
                    } else {
                        let next_decay = (0.2 * 100.0_f32.powf(x.clamp(0.0, 1.0))).clamp(0.2, 20.0);
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, next_decay));
                    }
                    let next_mix = (y.clamp(0.0, 1.0) * 100.0).clamp(0.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, next_mix));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 2.0 } else { 6.0 };
                    let next_size = (size_pct + delta.signum() * step).clamp(10.0, 100.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, next_size));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 2, 2.4));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 10, 2.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 11, 2.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 65.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 8, 32.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("reverb-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

/// Visual stereo width vs frequency profile for Hay Utility Pro (Width + Bass Mono LR4).
#[allow(clippy::too_many_arguments)]
pub(super) fn render_utility_pro_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    gain_db: f32,
    width_pct: f32,
    bass_mono: bool,
    bass_freq_hz: f32,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    let hz_to_x = frequency::x;
    let width_norm = (width_pct / 200.0).clamp(0.0, 1.0);
    let cut_x = hz_to_x(bass_freq_hz);

    let pts: Vec<(f32, f32)> = (0..=64)
        .map(|i| {
            let nx = i as f32 / 64.0;
            let hz = frequency::hz(nx);
            let side_mag = if bass_mono {
                let r4 = (hz / bass_freq_hz.max(20.0)).powi(4);
                r4 / (1.0 + r4)
            } else {
                1.0
            };
            let y = (width_norm * side_mag).clamp(0.02, 0.98);
            (nx, y)
        })
        .collect();

    let bm_tag = if bass_mono {
        format!("Mono < {bass_freq_hz:.0}Hz")
    } else {
        "Full Stereo".into()
    };
    let gain_tag = if gain_db <= -59.9 {
        "−∞ dB".into()
    } else {
        format!("{gain_db:+.1} dB")
    };
    let readout = format!("W {width_pct:.0}% · {bm_tag} · {gain_tag}");
    let color = if bass_mono { ds.cyan } else { ds.accent };

    let model = CurveModel {
        grid_x: frequency::grid_x().into(),
        grid_y: vec![0.25, 0.5, 0.75],
        baseline: Some(0.5),
        curves: vec![CurvePath {
            points: pts,
            color,
            stroke_px: 2.2,
            fill_alpha: 32,
        }],
        anchors: vec![CurveAnchor {
            x: cut_x,
            y: width_norm.clamp(0.05, 0.95),
            stem: true,
            crosshair: true,
            color,
        }],
        header: "Drag X: Bass Freq · Y: Width · Wheel: Gain · Double-click: reset".into(),
        readout: readout.into(),
        x_labels: frequency::labels(),
        height_px: DEVICE_CURVE_H,
        ..Default::default()
    };

    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, .. } => {
                    let next_width = (y.clamp(0.0, 1.0) * 200.0).round().clamp(0.0, 200.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, next_width));
                    let hz = frequency::hz(x).round().clamp(50.0, 300.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, hz));
                }
                CurveGesture::Wheel { delta, fine, .. } => {
                    let step = if fine { 0.5 } else { 1.5 };
                    let next_gain = (gain_db + delta.signum() * step).clamp(-60.0, 24.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, next_gain));
                }
                CurveGesture::Reset => {
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 0, 0.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 1, 100.0));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, 3, 120.0));
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("utility-pro-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}

#[cfg(test)]
mod echo_curve_tests {
    use super::echo_taps;

    #[test]
    fn ping_pong_shows_the_first_left_then_the_first_right_and_stops_without_feedback() {
        let peaks = |feedback| {
            echo_taps(true, 250., 375., feedback, 1_000.).map(|path| {
                path.into_iter()
                    .filter(|&(_, gain)| gain > 0.)
                    .map(|(x, _)| (x * 1000.).round() as u32)
                    .collect::<Vec<_>>()
            })
        };
        assert_eq!(peaks(0.), [vec![250], vec![]]);
        assert_eq!(peaks(0.5), [vec![250, 875], vec![625]]);
    }
}
