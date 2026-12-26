use super::*;
/// Exact analytical 3-band crossover + SVF response curve for Hay Multiband Filter.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_multiband_filter_curve(
    ds: &DesignSystem,
    track: TrackId,
    fx_id: FxId,
    sample_rate: f64,
    low_xover: f32,
    high_xover: f32,
    solo: usize,
    modes: [usize; 3],
    cutoffs: [f32; 3],
    qs: [f32; 3],
    gains: [f32; 3],
    mix: f32,
    aligned: bool,
    complementary: bool,
    overlay: frequency::Overlay,
    cx: &mut Context<DawApp>,
) -> impl IntoElement {
    use elevate::primitives::multiband_filter::{MultibandFilter, SOLO_ALL};

    let hz_to_x = frequency::x;
    let db_to_y = frequency::gain_y;
    let map_pts = |pts: Vec<(f32, f32)>| -> Vec<(f32, f32)> {
        pts.into_iter().map(|(x, db)| (x, db_to_y(db))).collect()
    };

    let resp = MultibandFilter::response_for_sound(
        sample_rate,
        low_xover,
        high_xover,
        solo,
        modes,
        cutoffs,
        qs,
        gains,
        mix,
        aligned,
        complementary,
    );

    let band_colors = [ds.orange, ds.cyan, ds.pink];
    let anchors: Vec<CurveAnchor> = (0..3)
        .map(|b| CurveAnchor {
            x: hz_to_x(cutoffs[b]),
            y: db_to_y(gains[b]),
            stem: solo == SOLO_ALL || solo == b + 1,
            crosshair: solo == b + 1,
            color: band_colors[b],
        })
        .collect();

    let fmt_hz = |hz: f32| {
        if hz >= 1000.0 {
            format!("{:.1}k", hz / 1000.0)
        } else {
            format!("{hz:.0}")
        }
    };
    let solo_tag = match solo {
        1 => "SOLO LOW",
        2 => "SOLO MID",
        3 => "SOLO HIGH",
        _ if complementary => "3-Band · 6 dB/oct",
        _ => "3-Band LR4",
    };
    let readout = format!(
        "{solo_tag} · {}/{} Hz · {mix:.0}%",
        fmt_hz(low_xover),
        fmt_hz(high_xover)
    );

    let mut model = CurveModel {
        curves: vec![
            CurvePath {
                points: map_pts(resp.low),
                color: ds.orange,
                stroke_px: 1.5,
                fill_alpha: if solo == 1 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.mid),
                color: ds.cyan,
                stroke_px: 1.5,
                fill_alpha: if solo == 2 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.high),
                color: ds.pink,
                stroke_px: 1.5,
                fill_alpha: if solo == 3 { 36 } else { 14 },
            },
            CurvePath {
                points: map_pts(resp.total),
                color: ds.focus_ink(),
                stroke_px: 2.3,
                fill_alpha: 18,
            },
        ],
        anchors,
        header: "Drag node: Cutoff (X) + Gain (Y) · Wheel: Res Q · Double-click: reset".into(),
        readout: readout.into(),
        ..frequency::response()
    };
    model
        .grid_x
        .extend([hz_to_x(low_xover), hz_to_x(high_xover)]);
    model.height_px = crate::ui::components::device_layout::DEVICE_DUAL_CURVE_H;
    overlay.apply(&mut model);

    let band = move |anchor: Option<usize>| {
        if (1..=3).contains(&solo) {
            solo - 1
        } else {
            anchor.unwrap_or(1).min(2)
        }
    };
    let on_gesture: GestureHandler =
        Rc::new(cx.listener(move |this, gesture: &CurveGesture, _, cx| {
            match *gesture {
                CurveGesture::Move { x, y, anchor } => {
                    let b = band(anchor);
                    let cutoff_id = (4 + b * 4) as u32;
                    let gain_id = (6 + b * 4) as u32;
                    let hz = frequency::hz(x).round().clamp(20.0, 20_000.0);
                    let db = frequency::gain_db(y).clamp(-36.0, 12.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, cutoff_id, hz));
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, gain_id, db));
                }
                CurveGesture::Wheel {
                    delta,
                    fine,
                    anchor,
                } => {
                    let b = band(anchor);
                    let q_id = (5 + b * 4) as u32;
                    let step = if fine { 0.08 } else { 0.35 };
                    let next_q = (qs[b] + delta.signum() * step).clamp(0.5, 12.0);
                    let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, q_id, next_q));
                }
                CurveGesture::Reset => {
                    for &(p, v) in &[
                        (0u32, 200.0f32),
                        (1, 2400.0),
                        (2, 0.0),
                        (3, 0.0),
                        (4, 180.0),
                        (5, 0.71),
                        (6, 0.0),
                        (7, 0.0),
                        (8, 1200.0),
                        (9, 0.71),
                        (10, 0.0),
                        (11, 0.0),
                        (12, 6500.0),
                        (13, 0.71),
                        (14, 0.0),
                        (15, 100.0),
                    ] {
                        let _ = this.edit_fx(track, FxEdit::Parameter(fx_id, p, v));
                    }
                }
                CurveGesture::Commit => {}
            }
            cx.notify();
        }));

    interactive_curve_box(
        gpui::ElementId::Name(format!("multiband-filter-vis-{}", fx_id.0).into()),
        ds,
        model,
        on_gesture,
    )
}
